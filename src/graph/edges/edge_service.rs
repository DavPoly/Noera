//! Connecting, changing, disconnecting and restoring, and walking connections.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::edge_gateway;
use super::edge_model::{
    ConnectionDetails, ConnectionKey, Neighbor, NeighborRequest, Neighborhood,
};
use crate::common::constants::SKILL_TYPE;
use crate::common::errors::Error;
use crate::common::transaction::commit_unless_cancelled;
use crate::graph::node_ends::node_end_gateway::{self, LockedEnd};
use crate::graph::node_ends::node_end_service::check_ends;
use crate::graph::node_gateway;
use crate::graph::node_model::Node;
use crate::graph::skills::skill_model::SkillRelation;

/// Operations on connections.
///
/// Nothing is saved when a change fails, or when `is_cancelled` says after the writes
/// that the caller gave up.
#[derive(Clone)]
pub struct EdgeService {
    pool: PgPool,
}

impl EdgeService {
    /// Creates the service over a database.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Connects two live nodes, adding the relation name on its first use. A disconnected
    /// connection is not brought back: it stays in the history.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::SkillNotAtStart`],
    /// [`Error::AlreadyConnected`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn connect(
        &self,
        key: ConnectionKey,
        details: &ConnectionDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(&key).await?;
        edge_gateway::insert_relation(&mut transaction, &key.relation).await?;
        if !edge_gateway::insert_edge(&mut transaction, &key, details).await? {
            return Err(Error::AlreadyConnected);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
    }

    /// Replaces the details of a live connection and returns the old ones. The old row is
    /// kept, marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::SkillNotAtStart`],
    /// [`Error::NotConnected`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn update(
        &self,
        key: ConnectionKey,
        details: &ConnectionDetails,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<ConnectionDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(&key).await?;
        let replaced: ConnectionDetails = edge_gateway::delete_edge(&mut transaction, &key)
            .await?
            .ok_or(Error::NotConnected)?;
        edge_gateway::insert_edge(&mut transaction, &key, details).await?;
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(replaced)
    }

    /// Brings back the latest disconnected connection between two live nodes, and returns
    /// its note and dates.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::SkillNotAtStart`],
    /// [`Error::AlreadyConnected`], [`Error::NoRemovedConnection`], [`Error::Cancelled`] or
    /// [`Error::Database`].
    pub async fn restore(
        &self,
        key: ConnectionKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<ConnectionDetails, Error> {
        let mut transaction: Transaction<Postgres> = self.begin_change(&key).await?;
        if edge_gateway::is_connected(&mut transaction, &key).await? {
            return Err(Error::AlreadyConnected);
        }
        let restored: ConnectionDetails = edge_gateway::restore_edge(&mut transaction, &key)
            .await?
            .ok_or(Error::NoRemovedConnection)?;
        commit_unless_cancelled(transaction, is_cancelled).await?;
        Ok(restored)
    }

    /// Disconnects two nodes, deleted or not. The connection is kept, marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotConnected`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn disconnect(
        &self,
        key: ConnectionKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        // Without this, a concurrent `restore` would still see the connection and be refused.
        node_end_gateway::lock_ends(&mut transaction, key.ends()).await?;
        if edge_gateway::delete_edge(&mut transaction, &key)
            .await?
            .is_none()
        {
            return Err(Error::NotConnected);
        }
        commit_unless_cancelled(transaction, is_cancelled).await
    }

    /// The live nodes connected to a live node within the requested number of steps. A
    /// deleted node is neither returned nor walked through.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::NodeDeleted`] or [`Error::Database`].
    pub async fn neighbors(&self, request: NeighborRequest) -> Result<Neighborhood, Error> {
        let start: Node = node_gateway::find_node(&self.pool, request.start_id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        if start.deleted_at.is_some() {
            return Err(Error::NodeDeleted);
        }
        let neighbors: Vec<Neighbor> = edge_gateway::find_neighbors(&self.pool, &request).await?;
        let total: i64 = neighbors
            .first()
            .map_or(0, |neighbor: &Neighbor| -> i64 { neighbor.total });
        Ok(Neighborhood { neighbors, total })
    }

    /// All relation names ever used, in alphabetical order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn relations(&self) -> Result<Vec<String>, Error> {
        Ok(edge_gateway::list_relations(&self.pool).await?)
    }

    /// Starts a transaction with both ends locked, live and in an allowed direction.
    async fn begin_change(
        &self,
        key: &ConnectionKey,
    ) -> Result<Transaction<'static, Postgres>, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let ends: [(&str, Uuid); 2] = key.ends();
        let found: Vec<LockedEnd> = node_end_gateway::lock_ends(&mut transaction, ends).await?;
        check_ends(ends, &found)?;
        check_skill_is_at_start(key, &found)?;
        Ok(transaction)
    }
}

/// Refuses a relation of skills that points at a skill from something else.
fn check_skill_is_at_start(key: &ConnectionKey, found: &[LockedEnd]) -> Result<(), Error> {
    let is_skill = |id: Uuid| -> bool {
        found
            .iter()
            .any(|node: &LockedEnd| -> bool { node.id == id && node.node_type == SKILL_TYPE })
    };
    let is_skill_relation: bool = SkillRelation::ALL
        .into_iter()
        .any(|relation: SkillRelation| -> bool { relation.as_str() == key.relation });
    if is_skill_relation && is_skill(key.target_id) && !is_skill(key.source_id) {
        return Err(Error::SkillNotAtStart);
    }
    Ok(())
}
