//! SQL for chunks that need a vector: they have none, or one made by another model.

use pgvector::Vector;
use sqlx::pool::PoolConnection;
use sqlx::{PgConnection, PgPool, Postgres};
use uuid::Uuid;

use super::worker_constants::EMBEDDING_LOCK_KEY;

/// A chunk that waits for its vector.
#[derive(Debug, sqlx::FromRow)]
pub struct PendingChunk {
    /// Identifier of the chunk; an edit of the node replaces it.
    pub id: Uuid,
    /// Node the chunk belongs to.
    pub node_id: Uuid,
    /// Title of the node.
    pub title: String,
    /// Titles of the headings the chunk is under, outermost first.
    pub heading_path: Vec<String>,
    /// Text of the chunk.
    pub content: String,
}

/// A connection that holds the embedding lock, or `None` while another worker has it.
///
/// The lock belongs to the database session, so it needs no transaction. The connection is
/// closed when dropped, and Postgres frees the lock with it, also when a process dies.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn try_lock(pool: &PgPool) -> Result<Option<PoolConnection<Postgres>>, sqlx::Error> {
    let mut connection: PoolConnection<Postgres> = pool.acquire().await?;
    connection.close_on_drop();
    let is_locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(EMBEDDING_LOCK_KEY)
        .fetch_one(&mut *connection)
        .await?;
    Ok(is_locked.then_some(connection))
}

/// Frees the lock at once, rather than when the connection has closed.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn unlock(mut connection: PoolConnection<Postgres>) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(EMBEDDING_LOCK_KEY)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

/// Makes every chunk that failed wait again.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn clear_failures(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chunks SET embed_error = NULL WHERE embed_error IS NOT NULL")
        .execute(pool)
        .await?;
    Ok(())
}

/// Makes the failed chunks of one node wait again.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn clear_node_failures(
    connection: &mut PgConnection,
    node_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE chunks SET embed_error = NULL WHERE node_id = $1 AND embed_error IS NOT NULL",
    )
    .bind(node_id)
    .execute(connection)
    .await?;
    Ok(())
}

/// The next chunk that needs a vector of `model`, leaving out those that failed.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn next_pending(pool: &PgPool, model: &str) -> Result<Option<PendingChunk>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.id, c.node_id, n.title, \
         coalesce(c.heading_path, '{}') AS heading_path, c.content \
         FROM chunks c JOIN nodes n ON n.id = c.node_id \
         WHERE (c.embedding IS NULL OR c.model <> $1) AND c.embed_error IS NULL \
         ORDER BY n.updated_at, c.node_id, c.ordinal LIMIT 1",
    )
    .bind(model)
    .fetch_optional(pool)
    .await
}

/// Stores the vector of a chunk. Does nothing when the chunk has been replaced.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn store_vector(
    pool: &PgPool,
    id: Uuid,
    vector: Vector,
    model: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chunks SET embedding = $2, model = $3, embed_error = NULL WHERE id = $1")
        .bind(id)
        .bind(vector)
        .bind(model)
        .execute(pool)
        .await?;
    Ok(())
}

/// Stores why a chunk could not be embedded. Does nothing when the chunk has been
/// replaced or has a vector of `model` by now.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn store_failure(
    pool: &PgPool,
    id: Uuid,
    reason: &str,
    model: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE chunks SET embed_error = $2 \
         WHERE id = $1 AND (embedding IS NULL OR model <> $3)",
    )
    .bind(id)
    .bind(reason)
    .bind(model)
    .execute(pool)
    .await?;
    Ok(())
}
