//! SQL for to-dos.

use sqlx::PgConnection;

use super::todo_constants::{MAX_LISTED_TODOS, TODO_TYPE};
use super::todo_model::{Todo, TodoStatus};

/// The `WHERE` clause that the listing and its count share: `$1` is the to-do type, `$2`
/// the status of a to-do without one, and `$3` the wanted status.
macro_rules! matching_todos {
    () => {
        "WHERE node_type = $1 AND deleted_at IS NULL AND COALESCE(fields->>'status', $2) = $3"
    };
}

/// Live to-dos with this status, at most [`MAX_LISTED_TODOS`]: the earliest due first,
/// those without a due date last, then the latest change. A to-do without a status counts
/// as open.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_todos(
    connection: &mut PgConnection,
    status: TodoStatus,
) -> Result<Vec<Todo>, sqlx::Error> {
    // Compared byte by byte, so "2027" comes before "2027-03" and that before "2027-03-01".
    sqlx::query_as(concat!(
        "SELECT id, title, COALESCE(fields->>'status', $2) AS status, fields->>'due' AS due, \
         revision FROM nodes ",
        matching_todos!(),
        " ORDER BY (fields->>'due') COLLATE \"C\" NULLS LAST, updated_at DESC, id LIMIT $4",
    ))
    .bind(TODO_TYPE)
    .bind(TodoStatus::Open.as_str())
    .bind(status.as_str())
    .bind(i64::from(MAX_LISTED_TODOS))
    .fetch_all(connection)
    .await
}

/// How many to-dos [`list_todos`] matches, without the cap.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn count_todos(
    connection: &mut PgConnection,
    status: TodoStatus,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(concat!("SELECT count(*) FROM nodes ", matching_todos!()))
        .bind(TODO_TYPE)
        .bind(TodoStatus::Open.as_str())
        .bind(status.as_str())
        .fetch_one(connection)
        .await
}
