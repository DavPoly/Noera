//! Limits of the embedding status.

/// Largest number of notes that `search` names as not fully embedded.
pub const MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES: u32 = 10;
/// Notes a page of `list_not_fully_embedded` holds when no limit is given.
pub const DEFAULT_NOT_FULLY_EMBEDDED_PAGE: u32 = 20;
/// Largest page of `list_not_fully_embedded`.
pub const MAX_NOT_FULLY_EMBEDDED_PAGE: u32 = 100;
