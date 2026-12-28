//! SQL for connections and their relation names.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::edge_constants::MAX_NEIGHBORS;
use super::edge_model::{ConnectionKey, Neighbor, NeighborRequest, Note, RestoredEdge};

/// A locked node: its id, whether it is deleted and its type.
pub type LockedEnd = (Uuid, bool, String);

/// Locks both ends against changes until the transaction ends, in id order so that two
/// calls cannot block each other. Returns each node found.
pub async fn lock_ends(
    connection: &mut PgConnection,
    ids: [Uuid; 2],
) -> Result<Vec<LockedEnd>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, deleted_at IS NOT NULL, node_type FROM nodes WHERE id = ANY($1) \
         ORDER BY id FOR UPDATE",
    )
    .bind(ids.as_slice())
    .fetch_all(connection)
    .await
}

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
    note: Option<&Note>,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO edges (source_id, target_id, relation, note) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (source_id, relation, target_id) WHERE deleted_at IS NULL DO NOTHING",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .bind(note.map(Note::as_str))
    .execute(connection)
    .await?
    .rows_affected();
    Ok(inserted == 1)
}

/// Brings back the latest disconnected connection, unless there is none or the two are
/// connected this way already.
pub async fn restore_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<Option<RestoredEdge>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE edges SET deleted_at = NULL WHERE id = ( \
         SELECT id FROM edges WHERE source_id = $1 AND target_id = $2 AND relation = $3 \
         AND deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 1 \
         ) AND NOT EXISTS ( \
         SELECT 1 FROM edges WHERE source_id = $1 AND target_id = $2 AND relation = $3 \
         AND deleted_at IS NULL \
         ) RETURNING note",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .fetch_optional(connection)
    .await
}

/// Marks a connection disconnected, and says whether there was one.
pub async fn delete_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<bool, sqlx::Error> {
    let deleted: u64 = sqlx::query(
        "UPDATE edges SET deleted_at = clock_timestamp() \
         WHERE source_id = $1 AND target_id = $2 AND relation = $3 AND deleted_at IS NULL",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(deleted == 1)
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
           SELECT ends.node_id, ends.neighbor_id, source_id, target_id, relation, note FROM edges \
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
             source_id, target_id, relation, note FROM reached \
           JOIN links ON links.neighbor_id = reached.id \
           JOIN reached AS previous \
             ON previous.id = links.node_id AND previous.distance = reached.distance - 1 \
           WHERE reached.distance > 0 \
           ORDER BY reached.id, links.node_id, relation, source_id \
         ) \
         SELECT id, node_type, title, distance, source_id, target_id, relation, note, \
           count(*) OVER () AS total \
         FROM found JOIN nodes USING (id) \
         ORDER BY distance, title, id LIMIT $3",
    )
    .bind(request.start_id)
    .bind(i64::from(request.depth))
    .bind(i64::from(MAX_NEIGHBORS))
    .fetch_all(pool)
    .await
}
