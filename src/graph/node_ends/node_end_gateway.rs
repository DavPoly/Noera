//! SQL for the two ends of a change.

use sqlx::PgConnection;
use uuid::Uuid;

/// A locked node.
#[derive(Debug, sqlx::FromRow)]
pub struct LockedEnd {
    /// Identifier.
    pub id: Uuid,
    /// Whether it is deleted.
    pub is_deleted: bool,
    /// Name of the node type.
    pub node_type: String,
}

/// Locks both ends against changes until the transaction ends, in id order so that two
/// calls cannot block each other. Returns each node found.
pub async fn lock_ends(
    connection: &mut PgConnection,
    ends: [(&'static str, Uuid); 2],
) -> Result<Vec<LockedEnd>, sqlx::Error> {
    let ids: [Uuid; 2] = ends.map(|(_, id): (&str, Uuid)| -> Uuid { id });
    sqlx::query_as(
        "SELECT id, deleted_at IS NOT NULL AS is_deleted, node_type FROM nodes \
         WHERE id = ANY($1) ORDER BY id FOR UPDATE",
    )
    .bind(ids.as_slice())
    .fetch_all(connection)
    .await
}
