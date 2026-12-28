//! Linking and unlinking skills.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::skill_constants::SKILL_TYPE;
use super::skill_gateway;
use super::skill_model::{LinkDetails, LinkKey};
use crate::common::errors::Error;
use crate::graph::edges::edge_gateway::{self, LockedEnd};
use crate::graph::edges::edge_service::{check_ends, finish};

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

    /// Links a live skill to another live node, or replaces the details of that link,
    /// bringing it back if it was removed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::NotASkill`],
    /// [`Error::Cancelled`] or [`Error::Database`].
    pub async fn link(
        &self,
        key: LinkKey,
        details: &LinkDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let ids: [Uuid; 2] = [key.skill_id, key.node_id];
        let found: Vec<LockedEnd> = edge_gateway::lock_ends(&mut transaction, ids).await?;
        let ends: [(&str, Uuid); 2] = [("skill_id", key.skill_id), ("node_id", key.node_id)];
        check_ends(ends, &found)?;
        if found.iter().any(|(id, _, node_type): &LockedEnd| -> bool {
            *id == key.skill_id && node_type != SKILL_TYPE
        }) {
            return Err(Error::NotASkill);
        }
        skill_gateway::upsert_link(&mut transaction, key, details).await?;
        finish(transaction, is_cancelled).await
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
        if !skill_gateway::delete_link(&mut transaction, key).await? {
            return Err(Error::NotLinked);
        }
        finish(transaction, is_cancelled).await
    }
}
