//! Giving stored chunks their vectors, one at a time.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::error::DatabaseError;
use sqlx::pool::PoolConnection;
use sqlx::{PgPool, Postgres};
use tokio::sync::Notify;

use super::worker_constants::{DATA_ERROR_CLASSES, DATABASE_RETRY_DELAY, IDLE_POLL_INTERVAL};
use super::worker_gateway::{self, PendingChunk};
use crate::common::errors::{EmbeddingError, describe_database_error};
use crate::graph::chunks::chunk_service::embedded_document;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};
use crate::retrieval::embedding::embedding_constants::EMBEDDING_DIMENSIONS;

/// Embeds the chunks that have no vector, or one made by another model. Clones share their
/// wake-up call.
#[derive(Clone)]
pub struct EmbeddingWorker {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
    chunks_waiting: Arc<Notify>,
}

impl EmbeddingWorker {
    /// Creates a worker over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            pool,
            embedder,
            chunks_waiting: Arc::default(),
        }
    }

    /// Says that chunks may be waiting. A call made while the worker is busy is kept.
    pub fn wake(&self) {
        self.chunks_waiting.notify_one();
    }

    /// Retries what failed before, then embeds waiting chunks for as long as it runs.
    /// When idle it waits to be woken, and also looks now and then, as another process may
    /// have left chunks behind. Database errors are logged and tried again after a pause.
    pub async fn run(self) {
        while let Err(error) = self.retry_failed().await {
            pause(&error).await;
        }
        loop {
            if let Err(error) = self.embed_pending().await {
                pause(&error).await;
                continue;
            }
            // Running out of time is the usual way to get to the next look.
            tokio::time::timeout(IDLE_POLL_INTERVAL, self.chunks_waiting.notified())
                .await
                .ok();
        }
    }

    /// Makes every chunk that failed wait again.
    ///
    /// # Errors
    ///
    /// Returns an error when the update fails.
    pub async fn retry_failed(&self) -> Result<(), sqlx::Error> {
        worker_gateway::clear_failures(&self.pool).await
    }

    /// Embeds waiting chunks until none is left. Returns at once, with chunks still waiting,
    /// when another worker on this database is doing so.
    ///
    /// # Errors
    ///
    /// Returns an error when a query fails.
    pub async fn embed_pending(&self) -> Result<(), sqlx::Error> {
        let Some(lock): Option<PoolConnection<Postgres>> =
            worker_gateway::try_lock(&self.pool).await?
        else {
            return Ok(());
        };
        while self.embed_next().await? {}
        worker_gateway::unlock(lock).await
    }

    /// Embeds one waiting chunk and stores its vector, or why there is none. Returns
    /// whether there was a chunk. It does not take the lock of [`Self::embed_pending`].
    ///
    /// # Errors
    ///
    /// Returns an error when a query fails.
    pub async fn embed_next(&self) -> Result<bool, sqlx::Error> {
        let model: &str = self.embedder.model_name();
        let Some(chunk): Option<PendingChunk> =
            worker_gateway::next_pending(&self.pool, model).await?
        else {
            return Ok(false);
        };
        match self.embed(&chunk).await {
            Ok(vector) => self.store(&chunk, vector).await?,
            // The message never quotes the note.
            Err(error) => self.record_failure(&chunk, &error.to_string()).await?,
        }
        Ok(true)
    }

    /// Stores a vector, or why the database refuses it. Other errors are returned.
    async fn store(&self, chunk: &PendingChunk, vector: Vector) -> Result<(), sqlx::Error> {
        let model: &str = self.embedder.model_name();
        match worker_gateway::store_vector(&self.pool, chunk.id, vector, model).await {
            Err(error) if is_data_error(&error) => {
                let reason: String = format!(
                    "the database refused the vector ({})",
                    describe_database_error(&error)
                );
                self.record_failure(chunk, &reason).await
            }
            other => other,
        }
    }

    async fn record_failure(&self, chunk: &PendingChunk, reason: &str) -> Result<(), sqlx::Error> {
        tracing::error!(node_id = %chunk.node_id, %reason, "embedding failed");
        let model: &str = self.embedder.model_name();
        worker_gateway::store_failure(&self.pool, chunk.id, reason, model).await
    }

    async fn embed(&self, chunk: &PendingChunk) -> Result<Vector, EmbeddingError> {
        let (title, text): (String, String) =
            embedded_document(&chunk.title, &chunk.heading_path, &chunk.content);
        let vector: Vec<f32> = run_blocking(
            &self.embedder,
            move |model: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
                model.embed_document(&title, &text)
            },
        )
        .await?;
        // The database would refuse these on every try.
        if vector.len() != EMBEDDING_DIMENSIONS {
            return Err(EmbeddingError::Model(
                "the model returned a vector of the wrong size".to_owned(),
            ));
        }
        if !vector
            .iter()
            .all(|value: &f32| -> bool { value.is_finite() })
        {
            return Err(EmbeddingError::Model(
                "the model returned a vector with invalid numbers".to_owned(),
            ));
        }
        Ok(Vector::from(vector))
    }
}

fn is_data_error(error: &sqlx::Error) -> bool {
    let code: Option<String> =
        error
            .as_database_error()
            .and_then(|database: &dyn DatabaseError| -> Option<String> {
                database.code().map(Into::into)
            });
    code.is_some_and(|code: String| -> bool {
        DATA_ERROR_CLASSES
            .iter()
            .any(|class: &&str| -> bool { code.starts_with(class) })
    })
}

async fn pause(error: &sqlx::Error) {
    let message: String = describe_database_error(error);
    tracing::error!(%message, "embedding paused");
    tokio::time::sleep(DATABASE_RETRY_DELAY).await;
}
