//! Shapes of to-dos.

use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

/// Where a to-do stands.
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum TodoStatus {
    /// Still to be done.
    #[default]
    Open,
    /// Finished.
    Done,
    /// Given up.
    Dropped,
}

impl TodoStatus {
    /// The status as the `fields` of a to-do store it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Done => "done",
            Self::Dropped => "dropped",
        }
    }
}

/// A to-do as listed. A `todo` type that the user defined may lack either field.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Todo {
    /// Identifier of the node.
    pub id: Uuid,
    /// Name of the to-do.
    pub title: String,
    /// The stored status.
    pub status: Option<String>,
    /// The stored due year, month or day.
    pub due: Option<String>,
    /// Version number.
    pub revision: i32,
}

/// The result of a listing.
#[derive(Debug, Clone)]
pub struct TodoList {
    /// The matching to-dos, the earliest due first, at most
    /// [`MAX_LISTED_TODOS`](super::todo_constants::MAX_LISTED_TODOS).
    pub todos: Vec<Todo>,
    /// How many to-dos match, including those left out.
    pub total: i64,
}
