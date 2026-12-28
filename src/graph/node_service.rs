//! Saving and reading nodes.

use std::sync::Arc;

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::chunks::chunk_service;
use super::embedding_status::status_gateway;
use super::embedding_status::status_model::EmbeddingState;
use super::fields::field_validation;
use super::node_gateway;
use super::node_model::{ListRequest, NewNode, Node, NodeList, NodeSummary};
use super::node_types::type_gateway;
use super::node_types::type_model::NodeType;
use crate::common::errors::Error;
use crate::retrieval::chunking::chunk_model::Chunk;
use crate::retrieval::embedding::embedder::Embedder;

/// Operations on nodes.
#[derive(Clone)]
pub struct NodeService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl NodeService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Splits a node and checks its chunks, then saves them in one transaction. The
    /// chunks are embedded later by the
    /// [`EmbeddingWorker`](super::embedding_jobs::embedding_worker::EmbeddingWorker).
    ///
    /// Nothing is saved when the check fails, or when `is_cancelled` says before the check
    /// or after the writes that the caller gave up.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownNodeType`], [`Error::InvalidFields`],
    /// [`Error::InvalidSchema`], [`Error::TooManyChunks`], [`Error::Embedding`],
    /// [`Error::Cancelled`] or [`Error::Database`].
    pub async fn create(
        &self,
        node: NewNode,
        mut is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let node_type: NodeType = self.check_type(node.node_type()).await?;
        field_validation::check_against_blocking(node_type.field_schema, node.fields().clone())
            .await?;
        let chunks: Vec<Chunk> = chunk_service::prepare_chunks(
            &self.embedder,
            node.title(),
            node.body(),
            &mut is_cancelled,
        )
        .await?;

        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let saved: Node = node_gateway::insert_node(&mut transaction, &node).await?;
        let model: &str = self.embedder.model_name();
        chunk_service::replace_chunks(&mut transaction, saved.id, chunks, model).await?;
        if is_cancelled() {
            // Dropping the transaction rolls it back.
            return Err(Error::Cancelled);
        }
        transaction.commit().await?;
        Ok(saved)
    }

    /// Reads a whole node. A deleted node is returned with `deleted_at` set.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`] or [`Error::Database`].
    pub async fn get(&self, id: Uuid) -> Result<Node, Error> {
        node_gateway::find_node(&self.pool, id)
            .await?
            .ok_or(Error::NodeNotFound)
    }

    /// How far a node is embedded.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn embedding_state(&self, id: Uuid) -> Result<EmbeddingState, Error> {
        let model: &str = self.embedder.model_name();
        Ok(status_gateway::node_state(&self.pool, id, model).await?)
    }

    /// The newest live or deleted nodes up to the cap, latest change first, and the count
    /// of all that match, both as of the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownNodeType`] or [`Error::Database`].
    pub async fn list(&self, request: ListRequest) -> Result<NodeList, Error> {
        if let Some(node_type) = request.node_type() {
            self.check_type(node_type).await?;
        }
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let nodes: Vec<NodeSummary> = node_gateway::list_nodes(&mut snapshot, &request).await?;
        let total: i64 = node_gateway::count_nodes(&mut snapshot, &request).await?;
        snapshot.commit().await?;
        Ok(NodeList { nodes, total })
    }

    /// The type with this name, or [`Error::UnknownNodeType`] naming those that exist.
    /// All types are listed, not one looked up, so that the refusal can name them.
    async fn check_type(&self, node_type: &str) -> Result<NodeType, Error> {
        let mut known: Vec<NodeType> = type_gateway::list_types(&self.pool).await?;
        if let Some(position) = known
            .iter()
            .position(|known_type: &NodeType| -> bool { known_type.name == node_type })
        {
            return Ok(known.swap_remove(position));
        }
        let names: Vec<String> = known
            .into_iter()
            .map(|known_type: NodeType| -> String { known_type.name })
            .collect();
        Err(Error::UnknownNodeType {
            known: names.join(", "),
        })
    }
}
