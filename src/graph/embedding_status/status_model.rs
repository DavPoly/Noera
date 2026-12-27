//! Whether the chunks of notes have their vectors.

use uuid::Uuid;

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

/// A live node that is not fully embedded.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NotFullyEmbeddedNote {
    /// Identifier of the node.
    pub id: Uuid,
    /// Title of the node.
    pub title: String,
    /// Whether a chunk failed, rather than all missing ones waiting.
    pub has_failed: bool,
}

/// The live nodes that are not fully embedded.
#[derive(Debug, Clone)]
pub struct NotFullyEmbeddedNotes {
    /// Failed ones first, then the latest change first, at most
    /// [`MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES`](super::status_constants::MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES).
    pub notes: Vec<NotFullyEmbeddedNote>,
    /// How many there are, including those left out.
    pub total: i64,
}
