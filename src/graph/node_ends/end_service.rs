//! The checks and the commit of a change that joins two nodes.

use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::end_gateway::LockedEnd;
use crate::common::errors::Error;

/// Refuses a change unless both ends, each named by its input, were found and are not
/// deleted.
pub fn check_ends(ends: [(&'static str, Uuid); 2], found: &[LockedEnd]) -> Result<(), Error> {
    for (end, id) in ends {
        match found
            .iter()
            .find(|node: &&LockedEnd| -> bool { node.id == id })
        {
            None => return Err(Error::MissingEnd { end }),
            Some(node) if node.is_deleted => return Err(Error::DeletedEnd { end }),
            Some(_) => {}
        }
    }
    Ok(())
}

/// Commits, unless the caller gave up: dropping the transaction rolls it back.
pub async fn finish(
    transaction: Transaction<'_, Postgres>,
    is_cancelled: impl Fn() -> bool + Send,
) -> Result<(), Error> {
    if is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(transaction.commit().await?)
}
