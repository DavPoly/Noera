//! SQL for the chunks without a vector that are related to the results of a search.

use sqlx::PgConnection;
use uuid::Uuid;

use super::context_constants::MAX_RELATED_UNEMBEDDED_CHUNKS;
use super::context_model::RelatedChunk;

/// Chunks without a vector of `model`, of the live nodes among `result_ids` and of the
/// live nodes one connection away from them, in either direction.
///
/// `result_ids` is in the order of the results, best first, and may repeat a node. Chunks
/// of the result nodes come first, then chunks of connected ones; in each group, those of
/// the node related to the best result come first, each node in the order of its text. A
/// node that is related in both ways counts as a result node. At most
/// [`MAX_RELATED_UNEMBEDDED_CHUNKS`] are returned.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn related_unembedded_chunks(
    connection: &mut PgConnection,
    result_ids: &[Uuid],
    model: &str,
) -> Result<Vec<RelatedChunk>, sqlx::Error> {
    sqlx::query_as(
        "WITH results AS ( \
           SELECT node_id, position FROM unnest($1::uuid[]) \
             WITH ORDINALITY AS listed (node_id, position) \
         ), related AS ( \
           SELECT node_id, false AS is_linked, position FROM results \
           UNION ALL \
           SELECT ends.neighbor_id, true, results.position FROM edges \
           CROSS JOIN LATERAL \
             (VALUES (source_id, target_id), (target_id, source_id)) \
             AS ends (node_id, neighbor_id) \
           JOIN results ON results.node_id = ends.node_id \
           WHERE edges.deleted_at IS NULL \
         ), closest AS ( \
           SELECT DISTINCT ON (node_id) node_id, is_linked, position FROM related \
           ORDER BY node_id, is_linked, position \
         ) \
         SELECT n.id AS node_id, n.title, COALESCE(c.heading_path, '{}') AS heading_path, \
           c.content, closest.is_linked \
         FROM closest \
         JOIN nodes n ON n.id = closest.node_id AND n.deleted_at IS NULL \
         JOIN chunks c ON c.node_id = n.id AND (c.embedding IS NULL OR c.model <> $2) \
         ORDER BY closest.is_linked, closest.position, n.id, c.ordinal LIMIT $3",
    )
    .bind(result_ids)
    .bind(model)
    .bind(i64::from(MAX_RELATED_UNEMBEDDED_CHUNKS))
    .fetch_all(connection)
    .await
}
