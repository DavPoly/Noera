//! How the tools say whether `search` can find a note.

use schemars::JsonSchema;
use serde::Serialize;

use crate::graph::embedding_status::status_model::{
    EmbeddingState, NotFullyEmbeddedNote, NotFullyEmbeddedNotes,
};

/// Whether `search` can find all of a node.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum EmbeddingStateName {
    /// The whole note can be found.
    Ready,
    /// The note is still being embedded.
    Pending,
    /// Embedding failed; editing the note or restarting the server retries.
    Failed,
}

/// The embedding of one node.
#[derive(Debug, Serialize, JsonSchema)]
pub struct EmbeddingStatusOutput {
    /// How far the node is embedded.
    pub state: EmbeddingStateName,
    /// Why embedding failed, or null.
    pub reason: Option<String>,
}

impl From<EmbeddingState> for EmbeddingStatusOutput {
    fn from(state: EmbeddingState) -> Self {
        let (state, reason): (EmbeddingStateName, Option<String>) = match state {
            EmbeddingState::Ready => (EmbeddingStateName::Ready, None),
            EmbeddingState::Pending => (EmbeddingStateName::Pending, None),
            EmbeddingState::Failed(reason) => (EmbeddingStateName::Failed, Some(reason)),
        };
        Self { state, reason }
    }
}

/// The live notes that are not fully embedded, listed without their text.
/// Text of related unembedded chunks is in `related_unembedded_chunks`;
/// `get_node` gives a note's full text.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NotFullyEmbeddedOutput {
    /// Failed ones first, then the latest change first.
    pub notes: Vec<NotFullyEmbeddedNoteOutput>,
    /// Number of such notes, including those left out.
    pub total: i64,
}

impl From<NotFullyEmbeddedNotes> for NotFullyEmbeddedOutput {
    fn from(listed: NotFullyEmbeddedNotes) -> Self {
        Self {
            notes: listed.notes.into_iter().map(Into::into).collect(),
            total: listed.total,
        }
    }
}

/// One note that `search` cannot fully see: only id, title, state and reason,
/// no note text.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NotFullyEmbeddedNoteOutput {
    /// Identifier of the node.
    pub id: String,
    /// Name of the node.
    pub title: String,
    /// `pending` or `failed`.
    pub state: EmbeddingStateName,
    /// Why embedding failed, or null.
    pub reason: Option<String>,
}

impl From<NotFullyEmbeddedNote> for NotFullyEmbeddedNoteOutput {
    fn from(note: NotFullyEmbeddedNote) -> Self {
        let state: EmbeddingStateName = if note.reason.is_some() {
            EmbeddingStateName::Failed
        } else {
            EmbeddingStateName::Pending
        };
        Self {
            id: note.id.to_string(),
            title: note.title,
            state,
            reason: note.reason,
        }
    }
}
