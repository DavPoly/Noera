//! Shapes of to-dos.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Where a to-do stands.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, JsonSchema, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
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

/// A to-do as listed. A `todo` type that the user defined may lack either field in storage.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Todo {
    /// Identifier of the node.
    pub id: Uuid,
    /// Name of the to-do.
    pub title: String,
    /// The stored status, or open when none is stored.
    pub status: TodoStatus,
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn stored_status_is_the_serde_name_of_every_variant() {
        // The schema lists every name that serde accepts, so a new variant is covered.
        let schema: Value = json!(schemars::schema_for!(TodoStatus));
        let names: Vec<&str> = schema["oneOf"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|variant: &Value| -> Option<&str> { variant["const"].as_str() })
            .collect();

        assert_eq!(names.len(), 3, "{schema}");
        for name in names {
            let status: Option<TodoStatus> = serde_json::from_value(json!(name)).ok();

            assert_eq!(status.map(TodoStatus::as_str), Some(name));
        }
    }
}
