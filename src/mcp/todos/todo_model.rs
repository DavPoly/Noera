//! Input and output of `list_todos`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::graph::todos::todo_model::{Todo, TodoList, TodoStatus};

/// Input of `list_todos`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTodosInput {
    /// Only to-dos with this status.
    #[serde(default)]
    pub status: TodoStatus,
}

/// One to-do.
#[derive(Debug, Serialize, JsonSchema)]
pub struct TodoOutput {
    /// Identifier of the node.
    pub id: String,
    /// Name of the to-do.
    pub title: String,
    /// Its status, or null when it has none.
    pub status: Option<String>,
    /// When it is due, or null.
    pub due: Option<String>,
    /// Version number.
    pub revision: i32,
}

impl From<Todo> for TodoOutput {
    fn from(todo: Todo) -> Self {
        Self {
            id: todo.id.to_string(),
            title: todo.title,
            status: todo.status,
            due: todo.due,
            revision: todo.revision,
        }
    }
}

/// Output of `list_todos`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListTodosOutput {
    /// The to-dos, the earliest due first.
    pub todos: Vec<TodoOutput>,
    /// How many to-dos match, including those left out.
    pub total: i64,
}

impl From<TodoList> for ListTodosOutput {
    fn from(list: TodoList) -> Self {
        Self {
            todos: list.todos.into_iter().map(Into::into).collect(),
            total: list.total,
        }
    }
}
