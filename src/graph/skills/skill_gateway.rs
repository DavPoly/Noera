//! SQL for skill links.

use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgConnection, Row};
use uuid::Uuid;

use super::skill_constants::MAX_LISTED_SKILLS;
use super::skill_model::{LinkDetails, LinkKey, ListedLink, ListedSkill, SkillKind};
use crate::common::constants::SKILL_TYPE;

/// The `WHERE` clause that the listing and its count share: `$1` is the skill type and
/// `$2` the only skill wanted, or null.
macro_rules! matching_skills {
    () => {
        "WHERE node_type = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id = $2)"
    };
}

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

/// Live skills by name, without their links, at most [`MAX_LISTED_SKILLS`] after `offset`.
pub async fn list_skills(
    connection: &mut PgConnection,
    only: Option<Uuid>,
    offset: u32,
) -> Result<Vec<ListedSkill>, sqlx::Error> {
    // A `skill` type that the user defined may store another kind: it is left out.
    sqlx::query_as(concat!(
        "SELECT id::text AS id, title AS name, \
         CASE WHEN fields->>'kind' = ANY($5) THEN fields->>'kind' END AS kind, \
         fields->'level' AS level FROM nodes ",
        matching_skills!(),
        " ORDER BY title, nodes.id LIMIT $3 OFFSET $4",
    ))
    .bind(SKILL_TYPE)
    .bind(only)
    .bind(i64::from(MAX_LISTED_SKILLS))
    .bind(i64::from(offset))
    .bind(SkillKind::ALL.map(SkillKind::as_str).as_slice())
    .fetch_all(connection)
    .await
}

/// How many skills [`list_skills`] matches, on all pages.
pub async fn count_skills(
    connection: &mut PgConnection,
    only: Option<Uuid>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(concat!("SELECT count(*) FROM nodes ", matching_skills!()))
        .bind(SKILL_TYPE)
        .bind(only)
        .fetch_one(connection)
        .await
}

/// The latest live links of these skills to live nodes, at most `cap` for each. Each comes
/// with the id of its skill and how many links that skill has, including those left out.
pub async fn list_links(
    connection: &mut PgConnection,
    skill_ids: &[String],
    cap: u32,
) -> Result<Vec<(String, i64, ListedLink)>, sqlx::Error> {
    let tuples: Vec<PgRow> = sqlx::query(
        "SELECT * FROM ( \
           SELECT skill_id::text AS skill_id, node_id::text AS node_id, node_type, title, \
             relation, start_date, end_date, proof, \
             count(*) OVER (PARTITION BY skill_id) AS total_links, \
             row_number() OVER (PARTITION BY skill_id \
               ORDER BY skill_links.created_at DESC, skill_links.id) AS position \
           FROM skill_links JOIN nodes ON nodes.id = node_id AND nodes.deleted_at IS NULL \
           WHERE skill_links.deleted_at IS NULL AND skill_id = ANY($1::uuid[]) \
         ) AS ranked WHERE position <= $2 ORDER BY skill_id, position",
    )
    .bind(skill_ids)
    .bind(i64::from(cap))
    .fetch_all(connection)
    .await?;
    tuples
        .iter()
        .map(
            |tuple: &PgRow| -> Result<(String, i64, ListedLink), sqlx::Error> {
                let skill_id: String = tuple.try_get("skill_id")?;
                let total: i64 = tuple.try_get("total_links")?;
                Ok((skill_id, total, ListedLink::from_row(tuple)?))
            },
        )
        .collect()
}
