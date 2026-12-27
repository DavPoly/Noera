//! SQL for how far notes are embedded. A vector made by another model does not count.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::status_model::{EmbeddingState, NotFullyEmbeddedNote, NotFullyEmbeddedRequest};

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

/// The live nodes with a chunk that has no vector of `model`: failed ones first, then the
/// latest change first.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_not_fully_embedded(
    connection: &mut PgConnection,
    model: &str,
    request: NotFullyEmbeddedRequest,
) -> Result<Vec<NotFullyEmbeddedNote>, sqlx::Error> {
    sqlx::query_as(
        "SELECT n.id, n.title, min(c.embed_error) AS reason \
         FROM nodes n JOIN chunks c ON c.node_id = n.id \
         WHERE n.deleted_at IS NULL AND (c.embedding IS NULL OR c.model <> $1) \
         GROUP BY n.id \
         ORDER BY min(c.embed_error) IS NULL, n.updated_at DESC, n.id LIMIT $2 OFFSET $3",
    )
    .bind(model)
    .bind(i64::from(request.limit()))
    .bind(i64::from(request.offset()))
    .fetch_all(connection)
    .await
}

/// How many nodes [`list_not_fully_embedded`] has over all its pages.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn count_not_fully_embedded(
    connection: &mut PgConnection,
    model: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(DISTINCT n.id) FROM nodes n JOIN chunks c ON c.node_id = n.id \
         WHERE n.deleted_at IS NULL AND (c.embedding IS NULL OR c.model <> $1)",
    )
    .bind(model)
    .fetch_one(connection)
    .await
}
