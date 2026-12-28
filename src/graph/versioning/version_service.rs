//! Updating, deleting, restoring and reverting nodes.

use std::sync::Arc;

use serde_json::Value;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::version_constants::MAX_HISTORY_VERSIONS;
use super::version_gateway;
use super::version_model::{Content, History, NodeEdit, Target, Version, VersionSummary};
use crate::common::errors::Error;
use crate::graph::chunks::chunk_service;
use crate::graph::embedding_jobs::worker_gateway;
use crate::graph::fields::field_validation;
use crate::graph::node_gateway;
use crate::graph::node_model::Node;
use crate::graph::node_types::type_gateway;
use crate::graph::node_types::type_model::NodeType;
use crate::retrieval::chunking::chunk_model::Chunk;
use crate::retrieval::embedding::embedder::Embedder;

/// What one change does to a node.
enum Change {
    Rewrite {
        content: Content,
        /// `None` keeps the chunks: the text did not change.
        chunks: Option<Vec<Chunk>>,
    },
    Delete,
    Restore,
}

/// The state a node must be in for a change to apply to it.
#[derive(Clone, Copy)]
enum RequiredState {
    Live,
    Deleted,
}

/// Changes to existing nodes.
///
/// Every change names the revision it was made from and keeps the version it replaces.
/// Nothing is saved when it fails, or when `is_cancelled` says before the check or
/// after the writes that the caller gave up. Rewritten chunks are embedded later by the
/// [`EmbeddingWorker`](crate::graph::embedding_jobs::embedding_worker::EmbeddingWorker).
#[derive(Clone)]
pub struct VersionService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl VersionService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Replaces the values that the edit gives. Chunks are replaced only when it gives a
    /// title or a body; kept chunks that failed to embed are tried again.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeDeleted`], [`Error::InvalidFields`], [`Error::InvalidSchema`],
    /// [`Error::Embedding`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn update(
        &self,
        target: Target,
        edit: NodeEdit,
        mut is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let current: Node = self.fetch_editable_node(target).await?;
        if let Some(fields) = edit.fields() {
            let node_type: Option<NodeType> =
                type_gateway::find_type(&self.pool, &current.node_type).await?;
            let schema: Option<Value> = node_type
                .and_then(|node_type: NodeType| -> Option<Value> { node_type.field_schema });
            field_validation::check_against_blocking(schema, fields.clone()).await?;
        }
        let has_new_text: bool = edit.gives_text();
        let content: Content = edit.apply(Content {
            title: current.title,
            body: current.body,
            fields: current.fields,
        });
        let chunks: Option<Vec<Chunk>> = self
            .new_chunks(has_new_text, &content, &mut is_cancelled)
            .await?;
        let change: Change = Change::Rewrite { content, chunks };
        self.commit(target, change, is_cancelled).await
    }

    /// Saves the title, body and fields of an earlier revision as a new one. When its
    /// title and body are the current ones, the chunks are kept and those that failed
    /// to embed are tried again.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RevisionNotFound`] when the node had no such earlier revision,
    /// and otherwise what [`Self::update`] returns.
    pub async fn revert(
        &self,
        target: Target,
        revision: i32,
        mut is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let current: Node = self.fetch_editable_node(target).await?;
        if revision >= target.expected_revision {
            return Err(Error::RevisionNotFound);
        }
        let earlier: Version = version_gateway::find_version(&self.pool, target.id, revision)
            .await?
            .ok_or(Error::RevisionNotFound)?;
        let has_new_text: bool =
            earlier.summary.title != current.title || earlier.body != current.body;
        let content: Content = Content {
            title: earlier.summary.title,
            body: earlier.body,
            fields: earlier.fields,
        };
        let chunks: Option<Vec<Chunk>> = self
            .new_chunks(has_new_text, &content, &mut is_cancelled)
            .await?;
        let change: Change = Change::Rewrite { content, chunks };
        self.commit(target, change, is_cancelled).await
    }

    /// Marks a node deleted. Its chunks are kept, and search skips them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeAlreadyDeleted`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn delete(
        &self,
        target: Target,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.commit(target, Change::Delete, is_cancelled).await
    }

    /// Brings a deleted node back.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeNotDeleted`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn restore(
        &self,
        target: Target,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.commit(target, Change::Restore, is_cancelled).await
    }

    /// The versions of a node, deleted or not, with the body of `revision` when named,
    /// both as of the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionNotFound`] or
    /// [`Error::Database`].
    pub async fn history(&self, id: Uuid, revision: Option<i32>) -> Result<History, Error> {
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let versions: Vec<VersionSummary> =
            version_gateway::list_versions(&mut snapshot, id, MAX_HISTORY_VERSIONS).await?;
        let current_revision: i32 = versions.first().ok_or(Error::NodeNotFound)?.revision;
        let version: Option<Version> = match revision {
            Some(revision) => Some(
                version_gateway::find_version(&mut *snapshot, id, revision)
                    .await?
                    .ok_or(Error::RevisionNotFound)?,
            ),
            None => None,
        };
        snapshot.commit().await?;
        Ok(History {
            current_revision,
            versions,
            version,
        })
    }

    /// Reads the node; refuses one that is missing, deleted or past the expected revision.
    async fn fetch_editable_node(&self, target: Target) -> Result<Node, Error> {
        let node: Node = node_gateway::find_node(&self.pool, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        check_state(&node, target.expected_revision, RequiredState::Live)?;
        Ok(node)
    }

    /// The chunks to replace a node's chunks with, prepared from `content`; `None` keeps
    /// the current ones, as when the text did not change.
    async fn new_chunks(
        &self,
        has_new_text: bool,
        content: &Content,
        is_cancelled: &mut (impl Fn() -> bool + Send),
    ) -> Result<Option<Vec<Chunk>>, Error> {
        if !has_new_text {
            return Ok(None);
        }
        let chunks: Vec<Chunk> = chunk_service::prepare_chunks(
            &self.embedder,
            &content.title,
            &content.body,
            is_cancelled,
        )
        .await?;
        Ok(Some(chunks))
    }

    /// Applies a change in one transaction. The state is checked under a row lock, so a
    /// change that landed while this one was being prepared is seen.
    async fn commit(
        &self,
        target: Target,
        change: Change,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let current: Node = version_gateway::lock_node(&mut transaction, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        let required: RequiredState = match change {
            Change::Restore => RequiredState::Deleted,
            Change::Rewrite { .. } | Change::Delete => RequiredState::Live,
        };
        check_state(&current, target.expected_revision, required).map_err(
            |error: Error| -> Error {
                match (error, &change) {
                    (Error::NodeDeleted, Change::Delete) => Error::NodeAlreadyDeleted,
                    (error, _) => error,
                }
            },
        )?;
        version_gateway::archive_node(&mut transaction, target.id).await?;
        let saved: Node = self.write(&mut transaction, target, change).await?;
        if is_cancelled() {
            // Dropping the transaction rolls it back.
            return Err(Error::Cancelled);
        }
        transaction.commit().await?;
        Ok(saved)
    }

    async fn write(
        &self,
        connection: &mut PgConnection,
        target: Target,
        change: Change,
    ) -> Result<Node, sqlx::Error> {
        let (content, chunks): (Content, Option<Vec<Chunk>>) = match change {
            Change::Delete => {
                return version_gateway::set_deleted(connection, target.id, true).await;
            }
            Change::Restore => {
                return version_gateway::set_deleted(connection, target.id, false).await;
            }
            Change::Rewrite { content, chunks } => (content, chunks),
        };
        let saved: Node = version_gateway::rewrite_node(connection, target.id, &content).await?;
        match chunks {
            Some(chunks) => {
                let model: &str = self.embedder.model_name();
                chunk_service::replace_chunks(connection, target.id, chunks, model).await?;
            }
            // Editing retries what failed, also when the chunks are kept.
            None => worker_gateway::clear_node_failures(connection, target.id).await?,
        }
        Ok(saved)
    }
}

fn check_state(node: &Node, expected_revision: i32, required: RequiredState) -> Result<(), Error> {
    if node.revision != expected_revision {
        return Err(Error::RevisionConflict {
            current: node.revision,
        });
    }
    match (node.deleted_at.is_some(), required) {
        (true, RequiredState::Live) => Err(Error::NodeDeleted),
        (false, RequiredState::Deleted) => Err(Error::NodeNotDeleted),
        _ => Ok(()),
    }
}
