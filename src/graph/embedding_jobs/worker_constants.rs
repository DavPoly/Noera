//! Settings of the embedding worker.

use std::time::Duration;

/// Pause after a database error before the worker tries again.
pub const DATABASE_RETRY_DELAY: Duration = Duration::from_secs(30);
/// How often an idle worker looks for chunks that need a vector.
pub const IDLE_POLL_INTERVAL: Duration = Duration::from_mins(1);
/// Postgres advisory lock held by the one worker that embeds at a time; any fixed number.
pub const EMBEDDING_LOCK_KEY: i64 = 0x006e_6f65_7261;
/// SQLSTATE classes of refused data, which the same write would meet on every try.
pub const DATA_ERROR_CLASSES: [&str; 2] = ["22", "23"];
