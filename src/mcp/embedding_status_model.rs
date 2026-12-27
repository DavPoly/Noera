//! How the tools say whether `search` can find a note.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::graph::embedding_status::status_constants::{
    DEFAULT_NOT_FULLY_EMBEDDED_PAGE, MAX_NOT_FULLY_EMBEDDED_PAGE,
};
use crate::graph::embedding_status::status_model::{
    EmbeddingState, NotFullyEmbeddedNote, NotFullyEmbeddedNotes, NotFullyEmbeddedRequest,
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

/// The live notes that are not fully embedded.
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

/// One note that `search` cannot fully see.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NotFullyEmbeddedNoteOutput {
    /// Identifier of the node.
    pub id: String,
    /// Name of the node.
    pub title: String,
    /// `pending` or `failed`; `get_node` gives the reason of a failure.
    pub state: EmbeddingStateName,
}

impl From<NotFullyEmbeddedNote> for NotFullyEmbeddedNoteOutput {
    fn from(note: NotFullyEmbeddedNote) -> Self {
        let state: EmbeddingStateName = match note.reason {
            Some(_) => EmbeddingStateName::Failed,
            None => EmbeddingStateName::Pending,
        };
        Self {
            id: note.id.to_string(),
            title: note.title,
            state,
        }
    }
}

/// Input of `list_not_fully_embedded`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListNotFullyEmbeddedInput {
    /// Largest number of notes.
    #[serde(default = "default_page_limit")]
    #[schemars(range(min = 1, max = MAX_NOT_FULLY_EMBEDDED_PAGE))]
    pub limit: u32,
    /// Number of notes to skip.
    #[serde(default)]
    pub offset: u32,
}

fn default_page_limit() -> u32 {
    DEFAULT_NOT_FULLY_EMBEDDED_PAGE
}

/// Output of `list_not_fully_embedded`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListNotFullyEmbeddedOutput {
    /// Failed ones first, then the latest change first.
    pub notes: Vec<PagedNoteOutput>,
    /// Number of such notes, on every page.
    pub total: i64,
    /// Number of notes skipped.
    pub offset: u32,
    /// The `offset` of the next page, or null on the last one.
    pub next_offset: Option<i64>,
}

impl ListNotFullyEmbeddedOutput {
    /// Describes the page that was asked for.
    #[must_use]
    pub fn new(request: NotFullyEmbeddedRequest, listed: NotFullyEmbeddedNotes) -> Self {
        let offset: u32 = request.offset();
        let count: i64 = i64::try_from(listed.notes.len()).unwrap_or(i64::MAX);
        let end: i64 = i64::from(offset).saturating_add(count);
        Self {
            notes: listed.notes.into_iter().map(Into::into).collect(),
            total: listed.total,
            offset,
            next_offset: (end < listed.total).then_some(end),
        }
    }
}

/// One note of a page.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PagedNoteOutput {
    /// Identifier of the node.
    pub id: String,
    /// Name of the node.
    pub title: String,
    /// `pending` or `failed`, and why it failed.
    #[serde(flatten)]
    pub status: EmbeddingStatusOutput,
}

impl From<NotFullyEmbeddedNote> for PagedNoteOutput {
    fn from(note: NotFullyEmbeddedNote) -> Self {
        let state: EmbeddingState = match note.reason {
            Some(reason) => EmbeddingState::Failed(reason),
            None => EmbeddingState::Pending,
        };
        Self {
            id: note.id.to_string(),
            title: note.title,
            status: state.into(),
        }
    }
}
