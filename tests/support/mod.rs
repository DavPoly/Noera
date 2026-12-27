//! A deterministic stand-in for the embedding model.

// Not every test crate uses every helper.
#[allow(dead_code)]
pub mod mcp_client;

use std::sync::Arc;

use noera::common::errors::EmbeddingError;
use noera::graph::chunks::chunk_constants::MIN_CHUNK_CHARS;
use noera::graph::embedding_jobs::embedding_worker::EmbeddingWorker;
use noera::retrieval::embedding::embedder::Embedder;
use sqlx::PgPool;

const DIMENSIONS: usize = 768;

/// Counts words into hashed slots, so texts sharing words are close.
pub struct WordEmbedder;

impl Embedder for WordEmbedder {
    fn model_name(&self) -> &'static str {
        "word-test-model"
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        Ok(word_vector(&format!("{title} {body}")))
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        Ok(word_vector(query))
    }
}

/// Text long enough for its section to have a chunk of its own.
// Not every test crate uses every helper.
#[allow(dead_code)]
pub fn long_text() -> String {
    "x".repeat(MIN_CHUNK_CHARS)
}

/// Gives every waiting chunk its vector, as the server's worker would.
// Not every test crate uses every helper.
#[allow(dead_code)]
pub async fn embed(pool: &PgPool) {
    embed_with(pool, Arc::new(WordEmbedder)).await;
}

/// Runs the worker with this embedder over every waiting chunk.
// Not every test crate uses every helper.
#[allow(dead_code)]
pub async fn embed_with(pool: &PgPool, embedder: Arc<dyn Embedder>) {
    EmbeddingWorker::new(pool.clone(), embedder)
        .embed_pending()
        .await
        .unwrap();
}

fn word_vector(text: &str) -> Vec<f32> {
    let mut vector: Vec<f32> = vec![0.0_f32; DIMENSIONS];
    let lowercase: String = text.to_lowercase();
    for word in lowercase
        .split(|c: char| -> bool { !c.is_alphanumeric() })
        .filter(|word: &&str| -> bool { !word.is_empty() })
    {
        let slot: usize = word
            .bytes()
            .fold(0_usize, |hash: usize, byte: u8| -> usize {
                (hash * 31 + usize::from(byte)) % DIMENSIONS
            });
        vector[slot] += 1.0;
    }
    let length: f32 = vector
        .iter()
        .map(|value: &f32| -> f32 { value * value })
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    vector
        .iter()
        .map(|value: &f32| -> f32 { value / length })
        .collect()
}
