//! SQL for listing skills.

use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgConnection, Row};
use uuid::Uuid;

use super::skill_constants::MAX_LISTED_SKILLS;
use super::skill_model::{ListedMapping, ListedSkill, SkillKind, SkillLevel, SkillRelation};
use crate::common::constants::SKILL_TYPE;

/// The `WHERE` clause that the listing and its count share: `$1` is the skill type and
/// `$2` the only skill wanted, or null.
macro_rules! matching_skills {
    () => {
        "WHERE node_type = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id = $2)"
    };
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

/// The latest live mappings of these skills to live nodes, at most `cap` for each. A mapping
/// is a connection from the skill with one of the [`SkillRelation`] names. Each comes with the
/// id of its skill and how many mappings that skill has, including those left out.
pub async fn list_mappings(
    connection: &mut PgConnection,
    skill_ids: &[String],
    cap: u32,
) -> Result<Vec<(String, i64, ListedMapping)>, sqlx::Error> {
    let rows: Vec<PgRow> = sqlx::query(
        "SELECT * FROM ( \
           SELECT source_id::text AS skill_id, target_id::text AS node_id, node_type, title, \
             relation, note, start_date, end_date, \
             count(*) OVER (PARTITION BY source_id) AS total_mappings, \
             row_number() OVER (PARTITION BY source_id \
               ORDER BY edges.created_at DESC, edges.id) AS position \
           FROM edges JOIN nodes ON nodes.id = target_id AND nodes.deleted_at IS NULL \
           WHERE edges.deleted_at IS NULL AND source_id = ANY($1::uuid[]) \
             AND relation = ANY($3) \
         ) AS ranked WHERE position <= $2 ORDER BY skill_id, position",
    )
    .bind(skill_ids)
    .bind(i64::from(cap))
    .bind(SkillRelation::ALL.map(SkillRelation::as_str).as_slice())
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
