//! Embedding the passages of a node, and storing them.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::PgConnection;
use uuid::Uuid;

use super::passage_constants::{
    HEADING_SEPARATOR, MAX_HEADING_PATH_CHARS, MAX_PASSAGE_CHARS, MAX_PASSAGES,
};
use crate::common::errors::{EmbeddingError, Error};
use crate::graph::node_gateway::{self, NewChunk};
use crate::retrieval::chunking::passage_model::Passage;
use crate::retrieval::chunking::split_markdown;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// A passage with its vector, ready to be stored.
pub(crate) struct EmbeddedPassage {
    passage: Passage,
    embedding: Vector,
}

/// Splits a body and embeds each passage, one model call each.
///
/// A body with nothing to split gives one empty passage, so that the title can be found.
///
/// # Errors
///
/// Returns [`Error::TooManyPassages`] before anything is embedded, [`Error::Embedding`],
/// or [`Error::Cancelled`] when `is_cancelled` says between two passages that the caller
/// gave up.
pub(crate) async fn embed_passages(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    body: &str,
    // Borrowed mutably so that the future stays `Send` without the closure being `Sync`.
    is_cancelled: &mut (impl Fn() -> bool + Send),
) -> Result<Vec<EmbeddedPassage>, Error> {
    let passages: Vec<Passage> = split_body(body)?;
    let mut ready: Vec<EmbeddedPassage> = Vec::with_capacity(passages.len());
    for passage in passages {
        if is_cancelled() {
            return Err(Error::Cancelled);
        }
        ready.push(embed_passage(embedder, title, passage).await?);
    }
    Ok(ready)
}

/// The passages of a body, at least one and at most [`MAX_PASSAGES`].
fn split_body(body: &str) -> Result<Vec<Passage>, Error> {
    let mut passages: Vec<Passage> = split_markdown(body, MAX_PASSAGE_CHARS);
    if passages.len() > MAX_PASSAGES {
        return Err(Error::TooManyPassages {
            count: passages.len(),
            max: MAX_PASSAGES,
        });
    }
    if passages.is_empty() {
        passages.push(Passage {
            heading_path: Vec::new(),
            content: String::new(),
        });
    }
    Ok(passages)
}

/// Embeds one passage under the node's title and its headings.
async fn embed_passage(
    embedder: &Arc<dyn Embedder>,
    title: &str,
    passage: Passage,
) -> Result<EmbeddedPassage, Error> {
    let heading_title: String = embedded_title(title, &passage.heading_path);
    // Indentation can exceed the passage limit, so it is not embedded.
    let text: String = passage.content.trim_start().to_owned();
    let embedding: Vec<f32> = run_blocking(
        embedder,
        move |model: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
            model.embed_document(&heading_title, &text)
        },
    )
    .await
    .map_err(|error: EmbeddingError| -> EmbeddingError {
        match error {
            EmbeddingError::TooLong { tokens, max } => {
                EmbeddingError::PassageTooLong { tokens, max }
            }
            other => other,
        }
    })?;
    Ok(EmbeddedPassage {
        passage,
        embedding: Vector::from(embedding),
    })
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

/// Replaces every stored passage of a node.
///
/// # Errors
///
/// Returns an error when a query fails.
pub(crate) async fn replace_passages(
    connection: &mut PgConnection,
    node_id: Uuid,
    passages: Vec<EmbeddedPassage>,
    model: &str,
) -> Result<(), sqlx::Error> {
    node_gateway::delete_chunks(connection, node_id).await?;
    for (ordinal, embedded) in (0_i32..).zip(passages) {
        let chunk: NewChunk = NewChunk {
            node_id,
            ordinal,
            content: &embedded.passage.content,
            heading_path: &embedded.passage.heading_path,
            embedding: embedded.embedding,
            model,
        };
        node_gateway::insert_chunk(connection, chunk).await?;
    }
    Ok(())
}
