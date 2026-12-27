//! Splitting a node into chunks that can be embedded, and storing them.

use std::sync::Arc;

use sqlx::PgConnection;
use uuid::Uuid;

use super::chunk_constants::{
    HEADING_SEPARATOR, MAX_CHUNK_CHARS, MAX_CHUNKS, MAX_HEADING_PATH_CHARS, MIN_CHUNK_CHARS,
};
use crate::common::errors::{EmbeddingError, Error};
use crate::graph::node_gateway::{self, NewChunk};
use crate::retrieval::chunking::chunk_model::Chunk;
use crate::retrieval::chunking::split_markdown;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// Splits a body and checks that each chunk can be embedded, without the model.
///
/// A body with nothing to split gives one empty chunk, so that the title can be found.
///
/// # Errors
///
/// - [`Error::Cancelled`] when `is_cancelled` says that the caller gave up.
/// - [`Error::TooManyChunks`] when the body splits into too many chunks.
/// - [`Error::Embedding`] when a chunk is too long or cannot be checked.
pub(crate) async fn prepare_chunks(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    body: &str,
    // Borrowed mutably so that the future stays `Send` without the closure being `Sync`.
    is_cancelled: &mut (impl Fn() -> bool + Send),
) -> Result<Vec<Chunk>, Error> {
    if is_cancelled() {
        return Err(Error::Cancelled);
    }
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
    let mut chunks: Vec<Chunk> = split_markdown(
        body,
        MIN_CHUNK_CHARS,
        MAX_CHUNK_CHARS,
        MAX_HEADING_PATH_CHARS,
    );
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

/// Replaces every stored chunk of a node; the new ones wait to be embedded.
///
/// # Errors
///
/// Returns an error when a query fails.
pub(crate) async fn replace_chunks(
    connection: &mut PgConnection,
    node_id: Uuid,
    chunks: Vec<Chunk>,
    model: &str,
) -> Result<(), sqlx::Error> {
    node_gateway::delete_chunks(connection, node_id).await?;
    for (ordinal, chunk) in (0_i32..).zip(chunks) {
        let new_chunk: NewChunk = NewChunk {
            node_id,
            ordinal,
            content: &chunk.content,
            heading_path: &chunk.heading_path,
            model,
        };
        node_gateway::insert_chunk(connection, new_chunk).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_many_chunks_are_refused() {
        let section: String = format!("# a\n\n{}\n\n", "b".repeat(MAX_CHUNK_CHARS - 10));

        let allowed: Result<Vec<Chunk>, Error> = split_body(&section.repeat(MAX_CHUNKS));
        let refused: Result<Vec<Chunk>, Error> = split_body(&section.repeat(MAX_CHUNKS + 1));

        assert!(allowed.is_ok_and(|chunks: Vec<Chunk>| -> bool { chunks.len() == MAX_CHUNKS }));
        assert!(matches!(
            refused,
            Err(Error::TooManyChunks { count, .. }) if count == MAX_CHUNKS + 1
        ));
    }
}
