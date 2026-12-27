//! Searching the knowledge graph and telling what the results cannot show.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::context_gateway;
use super::context_model::{RelatedChunk, SearchContext};
use crate::common::errors::Error;
use crate::graph::embedding_status::status_gateway;
use crate::graph::embedding_status::status_model::NotFullyEmbeddedNotes;
use crate::graph::node_gateway;
use crate::retrieval::embedding::embedder::Embedder;
use crate::retrieval::search::search_model::{SearchHit, SearchRequest};
use crate::retrieval::search::search_service::SearchService;

/// Search by meaning over the notes of the graph.
#[derive(Clone)]
pub struct SearchContextService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
    search: SearchService,
}

impl SearchContextService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        let search: SearchService = SearchService::new(pool.clone(), Arc::clone(&embedder));
        Self {
            pool,
            embedder,
            search,
        }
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
        let embedding: Vector = self.search.embed_query(&request).await?;
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let hits: Vec<SearchHit> = self
            .search
            .nearest(&mut snapshot, embedding, request.limit())
            .await?;
        let model: &str = self.embedder.model_name();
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
}
