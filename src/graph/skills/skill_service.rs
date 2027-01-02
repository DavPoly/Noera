//! Listing skills with their mappings.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::skill_constants::{MAX_MAPPINGS_OF_ONE_SKILL, MAX_MAPPINGS_PER_SKILL};
use super::skill_gateway;
use super::skill_model::{ListedMapping, ListedSkill, SkillList};
use crate::common::errors::Error;
use crate::graph::node_gateway;

/// Reads of skills.
#[derive(Clone)]
pub struct SkillService {
    pool: PgPool,
}

impl SkillService {
    /// Creates the service over a database.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// A page of the live skills, or only the one asked for whatever the `offset`, with
    /// their mappings to live nodes, and the count of all that match, as of the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn list(&self, only: Option<Uuid>, offset: u32) -> Result<SkillList, Error> {
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let offset: u32 = if only.is_some() { 0 } else { offset };
        let mut skills: Vec<ListedSkill> =
            skill_gateway::list_skills(&mut snapshot, only, offset).await?;
        let total: i64 = skill_gateway::count_skills(&mut snapshot, only).await?;
        let ids: Vec<String> = skills
            .iter()
            .map(|skill: &ListedSkill| -> String { skill.id.clone() })
            .collect();
        let cap: u32 = only.map_or(MAX_MAPPINGS_PER_SKILL, |_: Uuid| -> u32 {
            MAX_MAPPINGS_OF_ONE_SKILL
        });
        let mappings: Vec<(String, i64, ListedMapping)> =
            skill_gateway::list_mappings(&mut snapshot, &ids, cap).await?;
        snapshot.commit().await?;
        for (skill_id, total_mappings, mapping) in mappings {
            if let Some(skill) = skills
                .iter_mut()
                .find(|skill: &&mut ListedSkill| -> bool { skill.id == skill_id })
            {
                skill.total_mappings = total_mappings;
                skill.mappings.push(mapping);
            }
        }
        Ok(SkillList { skills, total })
    }
}
