//! SQL for skill links.

use sqlx::PgConnection;

use super::skill_model::{LinkDetails, LinkKey};

/// Inserts a link unless the two are linked this way already, and says whether it did.
pub async fn insert_link(
    connection: &mut PgConnection,
    key: LinkKey,
    details: &LinkDetails,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO skill_links (skill_id, node_id, relation, start_date, end_date, proof) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (skill_id, node_id, relation) WHERE deleted_at IS NULL DO NOTHING",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .bind(&details.start)
    .bind(&details.end)
    .bind(&details.proof)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(inserted == 1)
}

/// Marks the live link deleted and returns its details, if there was one.
pub async fn delete_link(
    connection: &mut PgConnection,
    key: LinkKey,
) -> Result<Option<LinkDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE skill_links SET deleted_at = clock_timestamp() \
         WHERE skill_id = $1 AND node_id = $2 AND relation = $3 AND deleted_at IS NULL \
         RETURNING start_date, end_date, proof",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_optional(connection)
    .await
}

/// Whether the two are linked this way now.
pub async fn is_linked(connection: &mut PgConnection, key: LinkKey) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM skill_links \
         WHERE skill_id = $1 AND node_id = $2 AND relation = $3 AND deleted_at IS NULL)",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_one(connection)
    .await
}

/// Brings back the latest removed link and returns its details, if there was one. The two
/// must not be linked this way now.
pub async fn restore_link(
    connection: &mut PgConnection,
    key: LinkKey,
) -> Result<Option<LinkDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE skill_links SET deleted_at = NULL WHERE id = ( \
         SELECT id FROM skill_links WHERE skill_id = $1 AND node_id = $2 AND relation = $3 \
         AND deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 1 \
         ) RETURNING start_date, end_date, proof",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_optional(connection)
    .await
}
