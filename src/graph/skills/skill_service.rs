//! Linking skills.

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

    /// Links a live skill to another live node.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::AlreadyLinked`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn link(
        &self,
        key: LinkKey,
        details: &LinkDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let ends: [(&str, Uuid); 2] = key.ends();
        let found: Vec<LockedEnd> = node_end_gateway::lock_ends(&mut transaction, ends).await?;
        check_ends(ends, &found)?;
        check_is_skill(key.skill_id, &found)?;
        if !skill_gateway::insert_link(&mut transaction, key, details).await? {
            return Err(Error::AlreadyLinked);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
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
