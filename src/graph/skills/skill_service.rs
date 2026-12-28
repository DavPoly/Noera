//! Listing skills, and mapping, unmapping, restoring and changing their mappings.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::skill_constants::{MAX_MAPPINGS_OF_ONE_SKILL, MAX_MAPPINGS_PER_SKILL};
use super::skill_gateway;
use super::skill_model::{ListedMapping, ListedSkill, MappingDetails, MappingKey, SkillList};
use crate::common::constants::SKILL_TYPE;
use crate::common::errors::Error;
use crate::common::transaction::commit_unless_cancelled;
use crate::graph::node_ends::node_end_gateway::{self, LockedEnd};
use crate::graph::node_ends::node_end_service::check_ends;
use crate::graph::node_gateway;

/// Operations on skill mappings. Nothing is saved when a change fails or is cancelled.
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

    /// Maps a live skill to another live node.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::AlreadyMapped`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn map_skill(
        &self,
        key: MappingKey,
        details: &MappingDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(key).await?;
        if !skill_gateway::insert_mapping(&mut transaction, key, details).await? {
            return Err(Error::AlreadyMapped);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
    }

    /// Removes a mapping, whether or not its nodes are deleted. It is kept, marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotMapped`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn unmap(
        &self,
        key: MappingKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        // Without this, a concurrent `update` could replace the row being removed, and this
        // would find no mapping.
        node_end_gateway::lock_ends(&mut transaction, key.ends()).await?;
        if skill_gateway::delete_mapping(&mut transaction, key)
            .await?
            .is_none()
        {
            return Err(Error::NotMapped);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
    }

    /// Replaces the details of a live mapping and returns the old ones. The old row is kept,
    /// marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::NotMapped`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn update(
        &self,
        key: MappingKey,
        details: &MappingDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<MappingDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(key).await?;
        let replaced: MappingDetails = skill_gateway::delete_mapping(&mut transaction, key)
            .await?
            .ok_or(Error::NotMapped)?;
        skill_gateway::insert_mapping(&mut transaction, key, details).await?;
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(replaced)
    }

    /// Brings back the latest removed mapping between a live skill and a live node, and
    /// returns its details.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::AlreadyMapped`], [`Error::NoRemovedMapping`], [`Error::Cancelled`] or
    /// [`Error::Database`].
    pub async fn restore(
        &self,
        key: MappingKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<MappingDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(key).await?;
        if skill_gateway::is_mapped(&mut transaction, key).await? {
            return Err(Error::AlreadyMapped);
        }
        let restored: MappingDetails = skill_gateway::restore_mapping(&mut transaction, key)
            .await?
            .ok_or(Error::NoRemovedMapping)?;
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(restored)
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

    /// Starts a transaction with both ends locked, live and of the right types.
    async fn begin_change(&self, key: MappingKey) -> Result<Transaction<'static, Postgres>, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let ends: [(&str, Uuid); 2] = key.ends();
        let found: Vec<LockedEnd> = node_end_gateway::lock_ends(&mut transaction, ends).await?;
        check_ends(ends, &found)?;
        check_is_skill(key.skill_id, &found)?;
        Ok(transaction)
    }
}

/// Refuses the mapping unless the node given as the skill has the skill type.
fn check_is_skill(skill_id: Uuid, found: &[LockedEnd]) -> Result<(), Error> {
    if found
        .iter()
        .any(|node: &LockedEnd| -> bool { node.id == skill_id && node.node_type != SKILL_TYPE })
    {
        return Err(Error::NotASkill);
    }
    Ok(())
}
