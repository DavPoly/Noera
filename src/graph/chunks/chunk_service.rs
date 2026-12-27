//! Embedding the chunks of a node, and storing them.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::PgConnection;
use uuid::Uuid;

use super::chunk_constants::{
    HEADING_SEPARATOR, MAX_CHUNK_CHARS, MAX_CHUNKS, MAX_HEADING_PATH_CHARS,
};
use crate::common::errors::{EmbeddingError, Error};
use crate::graph::node_gateway::{self, NewChunk};
use crate::retrieval::chunking::chunk_model::Chunk;
use crate::retrieval::chunking::split_markdown;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// A chunk with its vector, ready to be stored.
pub(crate) struct EmbeddedChunk {
    chunk: Chunk,
    embedding: Vector,
}

/// Splits a body, checks every chunk, then embeds each one, one model call each.
///
/// A body with nothing to split gives one empty chunk, so that the title can be found.
///
/// # Errors
///
/// - [`Error::TooManyChunks`] when the body splits into too many chunks.
/// - [`Error::Embedding`] when a chunk is too long, raised before any chunk is embedded, or
///   when the model fails.
/// - [`Error::Cancelled`] when `is_cancelled` says, at the start or between two chunks, that
///   the caller gave up.
pub(crate) async fn embed_chunks(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    body: &str,
    // Borrowed mutably so that the future stays `Send` without the closure being `Sync`.
    is_cancelled: &mut (impl Fn() -> bool + Send),
) -> Result<Vec<EmbeddedChunk>, Error> {
    if is_cancelled() {
        return Err(Error::Cancelled);
    }
    let chunks: Vec<Chunk> = prepare_chunks(embedder, title, body).await?;
    let mut ready: Vec<EmbeddedChunk> = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if is_cancelled() {
            return Err(Error::Cancelled);
        }
        ready.push(embed_chunk(embedder, title, chunk).await?);
    }
    Ok(ready)
}

/// Splits a body and checks that each chunk can be embedded, without the model.
async fn prepare_chunks(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    body: &str,
) -> Result<Vec<Chunk>, Error> {
    let chunks: Vec<Chunk> = split_body(body)?;
    let title: String = title.to_owned();
    let checked: Vec<Chunk> = run_blocking(
        embedder,
        move |model: &dyn Embedder| -> Result<Vec<Chunk>, EmbeddingError> {
            for chunk in &chunks {
                check_chunk(model, &title, chunk)?;
            }
            Ok(chunks)
        },
    )
    .await?;
    Ok(checked)
}

/// Reports `TooLong` as `ChunkTooLong`, so the error says that a chunk is at fault.
fn check_chunk(model: &dyn Embedder, title: &str, chunk: &Chunk) -> Result<(), EmbeddingError> {
    let (heading_title, text): (String, String) =
        embedded_document(title, &chunk.heading_path, &chunk.content);
    model
        .check_document(&heading_title, &text)
        .map_err(|error: EmbeddingError| -> EmbeddingError {
            match error {
                EmbeddingError::TooLong { tokens, max } => {
                    EmbeddingError::ChunkTooLong { tokens, max }
                }
                other => other,
            }
        })
}

/// The chunks of a body, at least one and at most [`MAX_CHUNKS`].
fn split_body(body: &str) -> Result<Vec<Chunk>, Error> {
    let mut chunks: Vec<Chunk> = split_markdown(body, MAX_CHUNK_CHARS);
    if chunks.len() > MAX_CHUNKS {
        return Err(Error::TooManyChunks {
            count: chunks.len(),
            max: MAX_CHUNKS,
        });
    }
    if chunks.is_empty() {
        chunks.push(Chunk {
            heading_path: Vec::new(),
            content: String::new(),
        });
    }
    Ok(chunks)
}

/// Embeds one chunk under the node's title and its headings.
async fn embed_chunk(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    chunk: Chunk,
) -> Result<EmbeddedChunk, Error> {
    let (heading_title, text): (String, String) =
        embedded_document(title, &chunk.heading_path, &chunk.content);
    let embedding: Vec<f32> = run_blocking(
        embedder,
        move |model: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
            model.embed_document(&heading_title, &text)
        },
    )
    .await?;
    Ok(EmbeddedChunk {
        chunk,
        embedding: Vector::from(embedding),
    })
}

/// The title and text that are embedded for a chunk.
pub(crate) fn embedded_document(
    title: &str,
    heading_path: &[String],
    content: &str,
) -> (String, String) {
    // Indentation can exceed the chunk limit, so it is not embedded.
    let text: String = content.trim_start().to_owned();
    (embedded_title(title, heading_path), text)
}

/// The node's title followed by the headings, such as `Title > Trip > Food`. When the
/// headings are too long, their end is kept, as the innermost ones say the most.
fn embedded_title(title: &str, heading_path: &[String]) -> String {
    if heading_path.is_empty() {
        return title.to_owned();
    }
    let headings: String = heading_path.join(HEADING_SEPARATOR);
    let room: usize = MAX_HEADING_PATH_CHARS - HEADING_SEPARATOR.len();
    let excess: usize = headings.chars().count().saturating_sub(room);
    let kept: String = headings.chars().skip(excess).collect();
    format!("{title}{HEADING_SEPARATOR}{kept}")
}

/// Replaces every stored chunk of a node.
///
/// # Errors
///
/// Returns an error when a query fails.
pub(crate) async fn replace_chunks(
    connection: &mut PgConnection,
    node_id: Uuid,
    chunks: Vec<EmbeddedChunk>,
    model: &str,
) -> Result<(), sqlx::Error> {
    node_gateway::delete_chunks(connection, node_id).await?;
    for (ordinal, embedded) in (0_i32..).zip(chunks) {
        let new_chunk: NewChunk = NewChunk {
            node_id,
            ordinal,
            content: &embedded.chunk.content,
            heading_path: &embedded.chunk.heading_path,
            embedding: embedded.embedding,
            model,
        };
        node_gateway::insert_chunk(connection, new_chunk).await?;
    }
    Ok(())
}
