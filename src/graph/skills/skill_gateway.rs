//! SQL for skill links.

use sqlx::PgConnection;

use super::skill_model::{LinkDetails, LinkKey};

/// Saves a link, replacing the details of the same one and bringing it back if unlinked.
pub async fn upsert_link(
    connection: &mut PgConnection,
    key: LinkKey,
    details: &LinkDetails,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO skill_links (skill_id, node_id, relation, start_date, end_date, proof) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (skill_id, node_id, relation) DO UPDATE SET \
         start_date = EXCLUDED.start_date, end_date = EXCLUDED.end_date, \
         proof = EXCLUDED.proof, updated_at = now(), deleted_at = NULL",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .bind(&details.start)
    .bind(&details.end)
    .bind(&details.proof)
    .execute(connection)
    .await?;
    Ok(())
}

/// Marks a link removed, and says whether there was one.
pub async fn delete_link(connection: &mut PgConnection, key: LinkKey) -> Result<bool, sqlx::Error> {
    let deleted: u64 = sqlx::query(
        "UPDATE skill_links SET deleted_at = now(), updated_at = now() \
         WHERE skill_id = $1 AND node_id = $2 AND relation = $3 AND deleted_at IS NULL",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(deleted == 1)
}
