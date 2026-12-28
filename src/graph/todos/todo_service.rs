//! Listing to-dos.

use sqlx::PgPool;

use super::todo_gateway;
use super::todo_model::{TodoList, TodoStatus};
use crate::common::errors::Error;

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

    /// The live to-dos with this status, the earliest due first, and their count.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn list(&self, status: TodoStatus) -> Result<TodoList, Error> {
        Ok(todo_gateway::list_todos(&self.pool, status).await?)
    }
}
