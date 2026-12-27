//! Searching the knowledge graph.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::pool::PoolConnection;
use sqlx::{PgConnection, PgPool, Postgres};

use super::search_gateway;
use super::search_model::{SearchHit, SearchRequest};
use crate::common::errors::{EmbeddingError, Error};
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// Search by meaning.
#[derive(Clone)]
pub struct SearchService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl SearchService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Embeds the query and returns the closest chunks, best first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Embedding`] or [`Error::Database`].
    pub async fn search(&self, request: SearchRequest) -> Result<Vec<SearchHit>, Error> {
        let embedding: Vector = self.embed_query(&request).await?;
        let mut connection: PoolConnection<Postgres> = self.pool.acquire().await?;
        self.nearest(&mut connection, embedding, request.limit())
            .await
    }

    /// The vector of a query, to be given to [`nearest`](Self::nearest).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Embedding`].
    pub async fn embed_query(&self, request: &SearchRequest) -> Result<Vector, Error> {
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

    /// The chunks closest to the vector of a query, at most `limit`, best first, read
    /// through `connection` so that the caller can read more from the same snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn nearest(
        &self,
        connection: &mut PgConnection,
        embedding: Vector,
        limit: u32,
    ) -> Result<Vec<SearchHit>, Error> {
        let model: &str = self.embedder.model_name();
        Ok(search_gateway::nearest_chunks(connection, embedding, model, limit).await?)
    }
}
