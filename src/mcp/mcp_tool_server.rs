//! The tools and the handshake of the MCP server.

use std::sync::Arc;

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde_json::{Map, Value};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::mcp_constants::{
    CREATE_NODE_DESCRIPTION, GET_NODE_DESCRIPTION, SEARCH_DESCRIPTION, SERVER_INSTRUCTIONS,
    SERVER_NAME,
};
use super::tool_model::{
    CreateNodeInput, GetNodeInput, NodeOutput, SavedNodeOutput, SearchInput, SearchOutput,
};
use crate::common::errors::{EmbeddingError, Error, ValidationError};
use crate::graph::edges::edge_service::EdgeService;
use crate::graph::embedding_jobs::embedding_worker::EmbeddingWorker;
use crate::graph::embedding_status::status_model::EmbeddingState;
use crate::graph::node_model::{NewNode, Node};
use crate::graph::node_service::NodeService;
use crate::graph::node_types::type_service::TypeService;
use crate::graph::search_context::context_model::SearchContext;
use crate::graph::search_context::context_service::SearchContextService;
use crate::graph::skills::skill_service::SkillService;
use crate::graph::todos::todo_service::TodoService;
use crate::graph::versioning::version_service::VersionService;
use crate::retrieval::embedding::embedder::Embedder;
use crate::retrieval::search::search_model::SearchRequest;

/// The MCP server of the knowledge graph.
#[derive(Clone)]
pub struct McpToolServer {
    pub(super) node_service: NodeService,
    pub(super) version_service: VersionService,
    pub(super) type_service: TypeService,
    pub(super) edge_service: EdgeService,
    pub(super) todo_service: TodoService,
    pub(super) skill_service: SkillService,
    pub(super) embedding_worker: EmbeddingWorker,
    search_context_service: SearchContextService,
}

#[tool_router]
impl McpToolServer {
    /// Creates the server over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            node_service: NodeService::new(pool.clone(), Arc::clone(&embedder)),
            version_service: VersionService::new(pool.clone(), Arc::clone(&embedder)),
            type_service: TypeService::new(pool.clone()),
            edge_service: EdgeService::new(pool.clone()),
            todo_service: TodoService::new(pool.clone()),
            skill_service: SkillService::new(pool.clone()),
            embedding_worker: EmbeddingWorker::new(pool.clone(), Arc::clone(&embedder)),
            search_context_service: SearchContextService::new(pool, embedder),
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
        let fields: Map<String, Value> = input.fields.unwrap_or_default();
        let node: NewNode = NewNode::new(input.node_type, input.title, input.body, fields)
            .map_err(|error: ValidationError| -> String { report("create_node", &error.into()) })?;
        let saved: Node = self
            .node_service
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
            .node_service
            .get(id)
            .await
            .map_err(|error: Error| -> String { report("get_node", &error) })?;
        let state: EmbeddingState = self
            .node_service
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
        let context: SearchContext = self
            .search_context_service
            .search(request)
            .await
            .map_err(|error: Error| -> String { report("search", &error) })?;
        tracing::info!(results = context.hits.len(), "search finished");
        Ok(Json(context.into()))
    }
}

impl McpToolServer {
    /// The answer about a node that was just saved. The change stands even when its status
    /// cannot be read, so that is not answered with an error, which would invite a retry.
    pub(super) async fn saved_output(&self, tool: &'static str, node: Node) -> SavedNodeOutput {
        let state: EmbeddingState = self
            .node_service
            .embedding_state(node.id)
            .await
            .unwrap_or_else(|error: Error| -> EmbeddingState {
                report(tool, &error);
                EmbeddingState::Pending
            });
        SavedNodeOutput::new(node, state)
    }
}

/// The id of a node. Text that is not a UUID cannot belong to any node.
pub(super) fn parse_id(tool: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::NodeNotFound)
}

/// The id of one of two nodes, named by its input.
pub(super) fn parse_end(tool: &'static str, end: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::MissingEnd { end })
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
        + Self::edge_router()
        + Self::todo_router()
        + Self::skill_router())
)]
impl ServerHandler for McpToolServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(SERVER_INSTRUCTIONS)
    }
}
