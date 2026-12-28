//! SQL for to-dos.

use sqlx::PgPool;

use super::todo_constants::{MAX_LISTED_TODOS, TODO_TYPE};
use super::todo_model::{Todo, TodoList, TodoStatus};

/// One row of the listing: a to-do and the count of all that match.
#[derive(sqlx::FromRow)]
struct TodoRow {
    /// The to-do.
    #[sqlx(flatten)]
    todo: Todo,
    /// How many to-dos match, without the cap.
    total: i64,
}

/// Live to-dos with this status, at most [`MAX_LISTED_TODOS`]: the earliest due first,
/// those without a due date last, then the latest change. A to-do without a status counts
/// as open.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_todos(pool: &PgPool, status: TodoStatus) -> Result<TodoList, sqlx::Error> {
    // Compared byte by byte, so "2027" comes before "2027-03" and that before "2027-03-01".
    let rows: Vec<TodoRow> = sqlx::query_as(
        "SELECT id, title, fields->>'status' AS status, fields->>'due' AS due, revision, \
         count(*) OVER () AS total FROM nodes \
         WHERE node_type = $1 AND deleted_at IS NULL \
         AND COALESCE(fields->>'status', $2) = $3 \
         ORDER BY (fields->>'due') COLLATE \"C\" NULLS LAST, updated_at DESC, id LIMIT $4",
    )
    .bind(TODO_TYPE)
    .bind(TodoStatus::Open.as_str())
    .bind(status.as_str())
    .bind(i64::from(MAX_LISTED_TODOS))
    .fetch_all(pool)
    .await?;
    let total: i64 = rows.first().map_or(0, |row: &TodoRow| -> i64 { row.total });
    Ok(TodoList {
        todos: rows
            .into_iter()
            .map(|row: TodoRow| -> Todo { row.todo })
            .collect(),
        total,
    })
}
