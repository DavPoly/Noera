//! Listing to-dos.

use sqlx::{PgPool, Postgres, Transaction};

use super::todo_gateway;
use super::todo_model::{Todo, TodoList, TodoStatus};
use crate::common::errors::Error;
use crate::graph::node_gateway;

/// Operations on to-dos.
#[derive(Clone)]
pub struct TodoService {
    pool: PgPool,
}

impl TodoService {
    /// Creates the service over a database.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The live to-dos with this status up to the cap, the earliest due first, and the
    /// count of all that match, both as of the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn list(&self, status: TodoStatus) -> Result<TodoList, Error> {
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let todos: Vec<Todo> = todo_gateway::list_todos(&mut snapshot, status).await?;
        let total: i64 = todo_gateway::count_todos(&mut snapshot, status).await?;
        snapshot.commit().await?;
        Ok(TodoList { todos, total })
    }
}
