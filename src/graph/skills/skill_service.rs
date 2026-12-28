//! Linking and unlinking skills, and changing the links.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::skill_gateway;
use super::skill_model::{LinkDetails, LinkKey};
use crate::common::constants::SKILL_TYPE;
use crate::common::errors::Error;
use crate::common::transaction::commit_unless_cancelled;
use crate::graph::node_ends::node_end_gateway::{self, LockedEnd};
use crate::graph::node_ends::node_end_service::check_ends;

/// Operations on skill links. Nothing is saved when a change fails or is cancelled.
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

    /// Links a live skill to another live node, and returns the details of the link.
    /// Without details, the latest removed link comes back with those it had.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::AlreadyLinked`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn link(
        &self,
        key: LinkKey,
        details: LinkDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<LinkDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(key).await?;
        if details.is_empty()
            && let Some(restored) = skill_gateway::restore_link(&mut transaction, key).await?
        {
            commit_unless_cancelled(transaction, is_cancelled).await?;
            return Ok(restored);
        }
        if !skill_gateway::insert_link(&mut transaction, key, &details).await? {
            return Err(Error::AlreadyLinked);
        }
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(details)
    }

    /// Removes a link, whether or not its nodes are deleted. It is kept, marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotLinked`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn unlink(
        &self,
        key: LinkKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        // Without this, a concurrent `link` could save a link without details instead of
        // restoring this one.
        node_end_gateway::lock_ends(&mut transaction, key.ends()).await?;
        if skill_gateway::delete_link(&mut transaction, key)
            .await?
            .is_none()
        {
            return Err(Error::NotLinked);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
    }

    /// Replaces the details of a live link and returns the old ones. The old row is kept,
    /// marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::NotLinked`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn update(
        &self,
        key: LinkKey,
        details: &LinkDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<LinkDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(key).await?;
        let replaced: LinkDetails = skill_gateway::delete_link(&mut transaction, key)
            .await?
            .ok_or(Error::NotLinked)?;
        skill_gateway::insert_link(&mut transaction, key, details).await?;
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(replaced)
    }

    /// Starts a transaction with both ends locked, live and of the right types.
    async fn begin_change(&self, key: LinkKey) -> Result<Transaction<'static, Postgres>, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let ends: [(&str, Uuid); 2] = key.ends();
        let found: Vec<LockedEnd> = node_end_gateway::lock_ends(&mut transaction, ends).await?;
        check_ends(ends, &found)?;
        check_is_skill(key.skill_id, &found)?;
        Ok(transaction)
    }
}

/// Refuses the link unless the node given as the skill has the skill type.
fn check_is_skill(skill_id: Uuid, found: &[LockedEnd]) -> Result<(), Error> {
    if found
        .iter()
        .any(|node: &LockedEnd| -> bool { node.id == skill_id && node.node_type != SKILL_TYPE })
    {
        return Err(Error::NotASkill);
    }
    Ok(())
}
