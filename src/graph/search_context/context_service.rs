//! Searching the knowledge graph and telling what the results cannot show.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::context_gateway;
use super::context_model::{RelatedChunk, SearchContext};
use crate::common::errors::{EmbeddingError, Error};
use crate::graph::embedding_status::status_gateway;
use crate::graph::embedding_status::status_model::NotFullyEmbeddedNotes;
use crate::graph::node_gateway;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};
use crate::retrieval::search::search_gateway;
use crate::retrieval::search::search_model::{SearchHit, SearchRequest};

/// Search by meaning over the notes of the graph, which also returns the related chunks that
/// are not embedded and the notes that are not fully embedded.
#[derive(Clone)]
pub struct SearchContextService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl SearchContextService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// The closest chunks, the related chunks without a vector and the notes not fully
    /// searchable, all as of the same moment, so that a note embedded meanwhile is not
    /// left out of all three.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Embedding`] or [`Error::Database`].
    pub async fn search(&self, request: SearchRequest) -> Result<SearchContext, Error> {
        // Before the snapshot, so that no transaction is open while the model runs.
        let embedding: Vector = self.embed_query(&request).await?;
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let model: &str = self.embedder.model_name();
        let hits: Vec<SearchHit> =
            search_gateway::nearest_chunks(&mut snapshot, embedding, model, request.limit())
                .await?;
        let result_ids: Vec<Uuid> = hits
            .iter()
            .map(|hit: &SearchHit| -> Uuid { hit.node_id })
            .collect();
        let related_unembedded_chunks: Vec<RelatedChunk> =
            context_gateway::related_unembedded_chunks(&mut snapshot, &result_ids, model).await?;
        let not_fully_embedded: NotFullyEmbeddedNotes =
            status_gateway::not_fully_embedded_notes(&mut snapshot, model).await?;
        snapshot.commit().await?;
        Ok(SearchContext {
            hits,
            related_unembedded_chunks,
            not_fully_embedded,
        })
    }

    async fn embed_query(&self, request: &SearchRequest) -> Result<Vector, Error> {
        let query: String = request.query().to_owned();
        let embedding: Vec<f32> = run_blocking(
            &self.embedder,
            move |model: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
                model.embed_query(&query)
            },
        )
        .await?;
        Ok(Vector::from(embedding))
    }
}
