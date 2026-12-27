//! Searching the knowledge graph.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::PgConnection;

use super::search_gateway;
use super::search_model::{SearchHit, SearchRequest};
use crate::common::errors::{EmbeddingError, Error};
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// Search by meaning.
#[derive(Clone)]
pub struct SearchService {
    embedder: Arc<dyn Embedder>,
}

impl SearchService {
    /// Creates the service over an embedding model.
    #[must_use]
    pub fn new(embedder: Arc<dyn Embedder>) -> Self {
        Self { embedder }
    }

    /// The name of the model that queries are embedded with.
    #[must_use]
    pub fn model_name(&self) -> &str {
        self.embedder.model_name()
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
