//! SQL for connections and their relation names.

use sqlx::{PgConnection, PgPool};

use super::edge_constants::MAX_NEIGHBORS;
use super::edge_model::{ConnectionDetails, ConnectionKey, Neighbor, NeighborRequest};

/// Adds a relation name unless it exists.
pub async fn insert_relation(connection: &mut PgConnection, name: &str) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO edge_types (name) VALUES ($1) ON CONFLICT (name) DO NOTHING")
        .bind(name)
        .execute(connection)
        .await?;
    Ok(())
}

/// All relation names, in alphabetical order.
pub async fn list_relations(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM edge_types ORDER BY name")
        .fetch_all(pool)
        .await
}

/// Inserts a connection unless the two are connected this way already, and says whether
/// it did.
pub async fn insert_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
    details: &ConnectionDetails,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO edges (source_id, target_id, relation, note, start_date, end_date) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (source_id, relation, target_id) WHERE deleted_at IS NULL DO NOTHING",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .bind(&details.note)
    .bind(&details.start)
    .bind(&details.end)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(inserted == 1)
}

/// Whether the two are connected this way now.
pub async fn is_connected(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM edges \
         WHERE source_id = $1 AND target_id = $2 AND relation = $3 AND deleted_at IS NULL)",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .fetch_one(connection)
    .await
}

/// Brings back the latest disconnected connection, if there was one. The two must not be
/// connected this way now.
pub async fn restore_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<Option<ConnectionDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE edges SET deleted_at = NULL WHERE id = ( \
         SELECT id FROM edges WHERE source_id = $1 AND target_id = $2 AND relation = $3 \
         AND deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 1 \
         ) RETURNING note, start_date, end_date",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .fetch_optional(connection)
    .await
}

/// Marks the live connection deleted and returns its details, if there was one.
pub async fn delete_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<Option<ConnectionDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE edges SET deleted_at = clock_timestamp() \
         WHERE source_id = $1 AND target_id = $2 AND relation = $3 AND deleted_at IS NULL \
         RETURNING note, start_date, end_date",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .fetch_optional(connection)
    .await
}

/// The live nodes within reach of the start.
///
/// A connection is stored in one direction, from `source_id` to `target_id`, but searched in
/// both. `links` therefore lists each one twice, once from each of its two nodes, as
/// `node_id` and its `neighbor_id`.
///
/// `walk` holds every node with each number of steps that leads to it, so the depth ends
/// it even in a cycle, and `reached` keeps the fewest. Each node is then given one of the
/// connections that come from a node at the previous step.
pub async fn find_neighbors(
    pool: &PgPool,
    request: &NeighborRequest,
) -> Result<Vec<Neighbor>, sqlx::Error> {
    sqlx::query_as(
        "WITH RECURSIVE links AS ( \
           SELECT ends.node_id, ends.neighbor_id, source_id, target_id, relation, note, \
             start_date, end_date FROM edges \
           CROSS JOIN LATERAL \
             (VALUES (source_id, target_id), (target_id, source_id)) \
             AS ends (node_id, neighbor_id) \
           JOIN nodes ON nodes.id = ends.neighbor_id AND nodes.deleted_at IS NULL \
           WHERE edges.deleted_at IS NULL \
         ), walk (id, distance) AS ( \
           SELECT $1::uuid, 0 \
           UNION \
           SELECT links.neighbor_id, walk.distance + 1 FROM walk \
           JOIN links ON links.node_id = walk.id WHERE walk.distance < $2 \
         ), reached AS ( \
           SELECT id, min(distance) AS distance FROM walk GROUP BY id \
         ), found AS ( \
           SELECT DISTINCT ON (reached.id) reached.id, reached.distance, \
             source_id, target_id, relation, note, start_date, end_date FROM reached \
           JOIN links ON links.neighbor_id = reached.id \
           JOIN reached AS previous \
             ON previous.id = links.node_id AND previous.distance = reached.distance - 1 \
           WHERE reached.distance > 0 \
           ORDER BY reached.id, links.node_id, relation, source_id \
         ) \
         SELECT id, node_type, title, distance, source_id, target_id, relation, note, \
           start_date, end_date, count(*) OVER () AS total \
         FROM found JOIN nodes USING (id) \
         ORDER BY distance, title, id LIMIT $3",
    )
    .bind(request.start_id)
    .bind(i64::from(request.depth))
    .bind(i64::from(MAX_NEIGHBORS))
    .fetch_all(pool)
    .await
}
