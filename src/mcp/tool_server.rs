//! The tools and the handshake of the MCP server.

use std::sync::Arc;

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::embedding_status_model::{ListNotFullyEmbeddedInput, ListNotFullyEmbeddedOutput};
use super::mcp_constants::{
    CREATE_NODE_DESCRIPTION, GET_NODE_DESCRIPTION, LIST_NOT_FULLY_EMBEDDED_DESCRIPTION,
    SEARCH_DESCRIPTION, SERVER_INSTRUCTIONS, SERVER_NAME,
};
use super::tool_model::{
    CreateNodeInput, GetNodeInput, NodeOutput, SavedNodeOutput, SearchInput, SearchOutput,
};
use crate::common::errors::{EmbeddingError, Error, ValidationError};
use crate::graph::edges::edge_service::EdgeService;
use crate::graph::embedding_jobs::embedding_worker::EmbeddingWorker;
use crate::graph::embedding_status::status_model::{
    EmbeddingState, NotFullyEmbeddedNotes, NotFullyEmbeddedRequest,
};
use crate::graph::node_model::{NewNode, Node};
use crate::graph::node_service::NodeService;
use crate::graph::node_types::type_service::TypeService;
use crate::graph::versioning::version_service::VersionService;
use crate::retrieval::embedding::embedder::Embedder;
use crate::retrieval::search::search_model::{SearchHit, SearchRequest};
use crate::retrieval::search::search_service::SearchService;

/// The MCP server of the knowledge graph.
#[derive(Clone)]
pub struct ToolServer {
    pub(super) nodes: NodeService,
    pub(super) versions: VersionService,
    pub(super) types: TypeService,
    pub(super) edges: EdgeService,
    pub(super) embedding_worker: EmbeddingWorker,
    search: SearchService,
}

#[tool_router]
impl ToolServer {
    /// Creates the server over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            nodes: NodeService::new(pool.clone(), Arc::clone(&embedder)),
            versions: VersionService::new(pool.clone(), Arc::clone(&embedder)),
            types: TypeService::new(pool.clone()),
            edges: EdgeService::new(pool.clone()),
            embedding_worker: EmbeddingWorker::new(pool.clone(), Arc::clone(&embedder)),
            search: SearchService::new(pool, embedder),
        }
    }

    /// The worker that embeds what this server saves. It has to be run for saved notes to
    /// become searchable.
    #[must_use]
    pub fn embedding_worker(&self) -> EmbeddingWorker {
        self.embedding_worker.clone()
    }

    #[tool(
        description = CREATE_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn create_node(
        &self,
        Parameters(input): Parameters<CreateNodeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedNodeOutput>, String> {
        let node: NewNode = NewNode::new(input.node_type, input.title, input.body)
            .map_err(|error: ValidationError| -> String { report("create_node", &error.into()) })?;
        let saved: Node = self
            .nodes
            .create(node, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("create_node", &error) })?;
        self.embedding_worker.wake();
        tracing::info!(node_id = %saved.id, "node saved");
        Ok(Json(self.saved_output("create_node", saved).await))
    }

    #[tool(
        description = GET_NODE_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_node(
        &self,
        Parameters(input): Parameters<GetNodeInput>,
    ) -> Result<Json<NodeOutput>, String> {
        let id: Uuid = parse_id("get_node", &input.id)?;
        let node: Node = self
            .nodes
            .get(id)
            .await
            .map_err(|error: Error| -> String { report("get_node", &error) })?;
        let state: EmbeddingState = self
            .nodes
            .embedding_state(id)
            .await
            .map_err(|error: Error| -> String { report("get_node", &error) })?;
        Ok(Json(NodeOutput::new(node, state)))
    }

    #[tool(
        description = SEARCH_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search(
        &self,
        Parameters(input): Parameters<SearchInput>,
    ) -> Result<Json<SearchOutput>, String> {
        let request: SearchRequest = SearchRequest::new(input.query, input.limit)
            .map_err(|error: ValidationError| -> String { report("search", &error.into()) })?;
        // Read first, so that a note embedded meanwhile is not left out of both lists.
        let not_fully_embedded: NotFullyEmbeddedNotes = self
            .nodes
            .not_fully_embedded_notes(NotFullyEmbeddedRequest::named_by_search())
            .await
            .map_err(|error: Error| -> String { report("search", &error) })?;
        let hits: Vec<SearchHit> = self
            .search
            .search(request)
            .await
            .map_err(|error: Error| -> String { report("search", &error) })?;
        tracing::info!(results = hits.len(), "search finished");
        Ok(Json(SearchOutput {
            results: hits.into_iter().map(Into::into).collect(),
            not_fully_embedded: not_fully_embedded.into(),
        }))
    }

    #[tool(
        description = LIST_NOT_FULLY_EMBEDDED_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_not_fully_embedded(
        &self,
        Parameters(input): Parameters<ListNotFullyEmbeddedInput>,
    ) -> Result<Json<ListNotFullyEmbeddedOutput>, String> {
        let request: NotFullyEmbeddedRequest =
            NotFullyEmbeddedRequest::new(input.limit, input.offset).map_err(
                |error: ValidationError| -> String {
                    report("list_not_fully_embedded", &error.into())
                },
            )?;
        let listed: NotFullyEmbeddedNotes = self
            .nodes
            .not_fully_embedded_notes(request)
            .await
            .map_err(|error: Error| -> String { report("list_not_fully_embedded", &error) })?;
        Ok(Json(ListNotFullyEmbeddedOutput::new(request, listed)))
    }
}

impl ToolServer {
    /// The answer about a node that was just saved. The change stands even when its status
    /// cannot be read, so that is not answered with an error, which would invite a retry.
    pub(super) async fn saved_output(&self, tool: &'static str, node: Node) -> SavedNodeOutput {
        let state: EmbeddingState = self.nodes.embedding_state(node.id).await.unwrap_or_else(
            |error: Error| -> EmbeddingState {
                report(tool, &error);
                EmbeddingState::Pending
            },
        );
        SavedNodeOutput::new(node, state)
    }
}

/// The id of a node. Text that is not a UUID cannot belong to any node.
pub(super) fn parse_id(tool: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::NodeNotFound)
}

/// Reads a UUID, answering text that is not one with `error`.
pub(super) fn parse_uuid(tool: &'static str, id: &str, error: &Error) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_: uuid::Error| -> String { report(tool, error) })
}

/// Logs failures of the server itself and returns the message for the client.
pub(super) fn report(tool: &'static str, error: &Error) -> String {
    let message: String = error.to_string();
    // The other variants are mistakes of the caller.
    if matches!(
        error,
        Error::Database(_) | Error::Embedding(EmbeddingError::Model(_))
    ) {
        tracing::error!(tool, %message, "tool failed");
    }
    message
}

#[tool_handler(
    router = (Self::tool_router()
        + Self::version_router()
        + Self::type_router()
        + Self::edge_router())
)]
impl ServerHandler for ToolServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(SERVER_INSTRUCTIONS)
    }
}
