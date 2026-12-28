//! SQL for skill mappings.

use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgConnection, Row};
use uuid::Uuid;

use super::skill_constants::MAX_LISTED_SKILLS;
use super::skill_model::{
    ListedMapping, ListedSkill, MappingDetails, MappingKey, SkillKind, SkillLevel,
};
use crate::common::constants::SKILL_TYPE;

/// The `WHERE` clause that the listing and its count share: `$1` is the skill type and
/// `$2` the only skill wanted, or null.
macro_rules! matching_skills {
    () => {
        "WHERE node_type = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id = $2)"
    };
}

/// Inserts a mapping unless the two are mapped this way already, and says whether it did.
pub async fn insert_mapping(
    connection: &mut PgConnection,
    key: MappingKey,
    details: &MappingDetails,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO skill_mappings (skill_id, node_id, relation, start_date, end_date, proof) \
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

/// Marks the live mapping deleted and returns its details, if there was one.
pub async fn delete_mapping(
    connection: &mut PgConnection,
    key: MappingKey,
) -> Result<Option<MappingDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE skill_mappings SET deleted_at = clock_timestamp() \
         WHERE skill_id = $1 AND node_id = $2 AND relation = $3 AND deleted_at IS NULL \
         RETURNING start_date, end_date, proof",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_optional(connection)
    .await
}

/// Whether the two are mapped this way now.
pub async fn is_mapped(
    connection: &mut PgConnection,
    key: MappingKey,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM skill_mappings \
         WHERE skill_id = $1 AND node_id = $2 AND relation = $3 AND deleted_at IS NULL)",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_one(connection)
    .await
}

/// Brings back the latest removed mapping and returns its details, if there was one. The two
/// must not be mapped this way now.
pub async fn restore_mapping(
    connection: &mut PgConnection,
    key: MappingKey,
) -> Result<Option<MappingDetails>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE skill_mappings SET deleted_at = NULL WHERE id = ( \
         SELECT id FROM skill_mappings WHERE skill_id = $1 AND node_id = $2 AND relation = $3 \
         AND deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 1 \
         ) RETURNING start_date, end_date, proof",
    )
    .bind(key.skill_id)
    .bind(key.node_id)
    .bind(key.relation)
    .fetch_optional(connection)
    .await
}

/// Live skills by name, without their mappings, at most [`MAX_LISTED_SKILLS`] after `offset`.
pub async fn list_skills(
    connection: &mut PgConnection,
    only: Option<Uuid>,
    offset: u32,
) -> Result<Vec<ListedSkill>, sqlx::Error> {
    // A `skill` type that the user defined may store other kinds and levels: they are left out.
    sqlx::query_as(concat!(
        "SELECT id::text AS id, title AS name, \
         CASE WHEN fields->>'kind' = ANY($5) THEN fields->>'kind' END AS kind, \
         CASE WHEN fields->>'level' = ANY($6) THEN fields->>'level' END AS level FROM nodes ",
        matching_skills!(),
        " ORDER BY title, nodes.id LIMIT $3 OFFSET $4",
    ))
    .bind(SKILL_TYPE)
    .bind(only)
    .bind(i64::from(MAX_LISTED_SKILLS))
    .bind(i64::from(offset))
    .bind(SkillKind::ALL.map(SkillKind::as_str).as_slice())
    .bind(SkillLevel::ALL.map(SkillLevel::as_str).as_slice())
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

/// The latest live mappings of these skills to live nodes, at most `cap` for each. Each comes
/// with the id of its skill and how many mappings that skill has, including those left out.
pub async fn list_mappings(
    connection: &mut PgConnection,
    skill_ids: &[String],
    cap: u32,
) -> Result<Vec<(String, i64, ListedMapping)>, sqlx::Error> {
    let rows: Vec<PgRow> = sqlx::query(
        "SELECT * FROM ( \
           SELECT skill_id::text AS skill_id, node_id::text AS node_id, node_type, title, \
             relation, start_date, end_date, proof, \
             count(*) OVER (PARTITION BY skill_id) AS total_mappings, \
             row_number() OVER (PARTITION BY skill_id \
               ORDER BY skill_mappings.created_at DESC, skill_mappings.id) AS position \
           FROM skill_mappings JOIN nodes ON nodes.id = node_id AND nodes.deleted_at IS NULL \
           WHERE skill_mappings.deleted_at IS NULL AND skill_id = ANY($1::uuid[]) \
         ) AS ranked WHERE position <= $2 ORDER BY skill_id, position",
    )
    .bind(skill_ids)
    .bind(i64::from(cap))
    .fetch_all(connection)
    .await?;
    rows.iter()
        .map(
            |row: &PgRow| -> Result<(String, i64, ListedMapping), sqlx::Error> {
                let skill_id: String = row.try_get("skill_id")?;
                let total: i64 = row.try_get("total_mappings")?;
                Ok((skill_id, total, ListedMapping::from_row(row)?))
            },
        )
        .collect()
}
