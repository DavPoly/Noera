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

/// A live node that is not fully embedded. It holds no text of the note.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NotFullyEmbeddedNote {
    /// Identifier of the node.
    pub id: Uuid,
    /// Title of the node.
    pub title: String,
    /// Why a chunk failed, or `None` when all missing ones are waiting.
    pub reason: Option<String>,
}

/// The live nodes that are not fully embedded, listed without their text.
#[derive(Debug, Clone)]
pub struct NotFullyEmbeddedNotes {
    /// Failed ones first, then the latest change first, at most
    /// `MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES`.
    pub notes: Vec<NotFullyEmbeddedNote>,
    /// How many there are, including those left out.
    pub total: i64,
}
