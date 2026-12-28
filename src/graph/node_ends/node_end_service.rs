//! Checks of the two ends of a change.

use uuid::Uuid;

use super::node_end_gateway::LockedEnd;
use crate::common::errors::Error;

/// Refuses a change unless both ends, each named by its input, were found and are not
/// deleted.
///
/// # Errors
///
/// Returns [`Error::MissingEnd`] or [`Error::DeletedEnd`], naming the first end refused.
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
