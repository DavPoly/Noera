//! SQL for how far notes are embedded. A vector made by another model does not count.

use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgConnection, PgPool, Row};
use uuid::Uuid;

use super::status_constants::MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES;
use super::status_model::{EmbeddingState, NotFullyEmbeddedNote, NotFullyEmbeddedNotes};

/// How far one node is embedded with `model`.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn node_state(
    pool: &PgPool,
    node_id: Uuid,
    model: &str,
) -> Result<EmbeddingState, sqlx::Error> {
    let (missing, reason): (i64, Option<String>) = sqlx::query_as(
        "SELECT count(*), min(embed_error) FROM chunks \
         WHERE node_id = $1 AND (embedding IS NULL OR model <> $2)",
    )
    .bind(node_id)
    .bind(model)
    .fetch_one(pool)
    .await?;
    Ok(match reason {
        Some(reason) => EmbeddingState::Failed(reason),
        None if missing > 0 => EmbeddingState::Pending,
        None => EmbeddingState::Ready,
    })
}

/// The live nodes with a chunk that has no vector of `model`.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn not_fully_embedded_notes(
    connection: &mut PgConnection,
    model: &str,
) -> Result<NotFullyEmbeddedNotes, sqlx::Error> {
    // The window counts every node before the limit cuts the list.
    let rows: Vec<PgRow> = sqlx::query(
        "SELECT n.id, n.title, min(c.embed_error) AS reason, \
         count(*) OVER () AS total \
         FROM nodes n JOIN chunks c ON c.node_id = n.id \
         WHERE n.deleted_at IS NULL AND (c.embedding IS NULL OR c.model <> $1) \
         GROUP BY n.id \
         ORDER BY min(c.embed_error) IS NULL, n.updated_at DESC, n.id LIMIT $2",
    )
    .bind(model)
    .bind(i64::from(MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES))
    .fetch_all(connection)
    .await?;
    let total: i64 = match rows.first() {
        Some(row) => row.try_get("total")?,
        None => 0,
    };
    let collected: Result<Vec<NotFullyEmbeddedNote>, sqlx::Error> =
        rows.iter().map(NotFullyEmbeddedNote::from_row).collect();
    let notes: Vec<NotFullyEmbeddedNote> = collected?;
    Ok(NotFullyEmbeddedNotes { notes, total })
}
