//! Ending database transactions.

use sqlx::{Postgres, Transaction};

use super::errors::Error;

/// Commits, unless the caller gave up: dropping the transaction rolls it back.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] or [`Error::Database`].
pub async fn commit_unless_cancelled(
    transaction: Transaction<'_, Postgres>,
    is_cancelled: impl Fn() -> bool + Send,
) -> Result<(), Error> {
    if is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(transaction.commit().await?)
}
