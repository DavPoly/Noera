//! Whether the chunks of notes have their vectors.

use uuid::Uuid;

use super::status_constants::{MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES, MAX_NOT_FULLY_EMBEDDED_PAGE};
use crate::common::errors::ValidationError;

/// Whether `search` can find all of a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbeddingState {
    /// Every chunk has its vector.
    Ready,
    /// Chunks wait to be embedded.
    Pending,
    /// A chunk could not be embedded, for this reason. It is tried again when the node is
    /// edited or the server restarts.
    Failed(String),
}

/// A page of the notes that are not fully embedded.
#[derive(Debug, Clone, Copy)]
pub struct NotFullyEmbeddedRequest {
    limit: u32,
    offset: u32,
}

impl NotFullyEmbeddedRequest {
    /// Checks the limits of a page: `limit` notes after skipping `offset`.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the limit is outside 1 to
    /// [`MAX_NOT_FULLY_EMBEDDED_PAGE`].
    pub fn new(limit: u32, offset: u32) -> Result<Self, ValidationError> {
        if !(1..=MAX_NOT_FULLY_EMBEDDED_PAGE).contains(&limit) {
            return Err(ValidationError::OutOfRange {
                field: "limit",
                min: 1,
                max: MAX_NOT_FULLY_EMBEDDED_PAGE,
            });
        }
        Ok(Self { limit, offset })
    }

    /// The first notes, as many as `search` names.
    #[must_use]
    pub fn named_by_search() -> Self {
        Self {
            limit: MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES,
            offset: 0,
        }
    }

    /// Largest number of notes wanted.
    #[must_use]
    pub fn limit(&self) -> u32 {
        self.limit
    }

    /// Number of notes to skip.
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }
}

/// A live node that is not fully embedded.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NotFullyEmbeddedNote {
    /// Identifier of the node.
    pub id: Uuid,
    /// Title of the node.
    pub title: String,
    /// Why a chunk failed, or `None` when all missing ones are waiting.
    pub reason: Option<String>,
}

/// One page of the live nodes that are not fully embedded.
#[derive(Debug, Clone)]
pub struct NotFullyEmbeddedNotes {
    /// Failed ones first, then the latest change first.
    pub notes: Vec<NotFullyEmbeddedNote>,
    /// How many there are, including those outside the page.
    pub total: i64,
}
