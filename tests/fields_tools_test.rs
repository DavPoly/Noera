//! Extra fields of nodes, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use sqlx::postgres::PgArguments;
use sqlx::query::QueryScalar;
use sqlx::{PgPool, Postgres};
use support::mcp_client::{Client, call, connect, create_id, error_text, output};
use support::{SwitchEmbedder, embed_with};

/// The schema of a task: a required `done` flag and nothing else.
fn task_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "done": { "type": "boolean" } },
        "required": ["done"],
        "additionalProperties": false
    })
}

/// A client of a server that has a `task` type with a required `done` field.
async fn connect_with_tasks(pool: PgPool) -> Client {
    let client: Client = connect(pool).await;
    let task: Value = json!({ "name": "task", "description": "Tasks", "fields": task_schema() });
    output(call(&client, "define_type", task).await);
    client
}

/// Saves a task that is not done and returns its id.
async fn create_task(client: &Client) -> Value {
    let task: Value = json!({
        "type": "task", "title": "Boiler", "body": "Service", "fields": { "done": false }
    });
    output(call(client, "create_node", task).await)["id"].clone()
}

/// The whole node, as `get_node` answers.
async fn read(client: &Client, id: &Value) -> Value {
    output(call(client, "get_node", json!({ "id": id })).await)
}

/// The type with this name, as `list_types_and_relations` answers.
fn type_named<'a>(listed: &'a Value, name: &str) -> &'a Value {
    listed["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node_type: &&Value| -> bool { node_type["name"] == name })
        .unwrap()
}

/// The number that a counting query gives.
async fn count(pool: &PgPool, query: QueryScalar<'_, Postgres, i64, PgArguments>) -> i64 {
    query.fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn schema_of_a_type_is_listed(pool: PgPool) {
    let client: Client = connect_with_tasks(pool).await;

    let listed: Value = output(call(&client, "list_types_and_relations", json!({})).await);

    assert_eq!(type_named(&listed, "note")["fields"], Value::Null);
    assert_eq!(type_named(&listed, "task")["fields"], task_schema());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unusable_schema_defines_no_type(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let task: Value =
        json!({ "name": "task", "description": "Tasks", "fields": { "type": "array" } });

    let message: String = error_text(&call(&client, "define_type", task).await);

    assert!(message.contains("JSON Schema"), "{message}");
    let saved_sql: &str = "SELECT count(*) FROM node_types WHERE name = 'task'";
    assert_eq!(count(&pool, sqlx::query_scalar(saved_sql)).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_fields_save_no_node(pool: PgPool) {
    let client: Client = connect_with_tasks(pool.clone()).await;

    for (node_type, fields, expected) in [
        ("task", None, "done"),
        ("task", Some(json!({ "done": "yes" })), "/done"),
        ("note", Some(json!({ "done": true })), "takes no fields"),
    ] {
        let node: Value = json!({ "type": node_type, "title": "A", "body": "", "fields": fields });

        let message: String = error_text(&call(&client, "create_node", node).await);

        assert!(message.contains(expected), "{message}");
    }
    assert_eq!(
        count(&pool, sqlx::query_scalar("SELECT count(*) FROM nodes")).await,
        0
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn fields_alone_are_replaced_and_the_chunks_are_kept(pool: PgPool) {
    let client: Client = connect_with_tasks(pool.clone()).await;
    let id: Value = create_task(&client).await;
    let before: Vec<sqlx::types::Uuid> = sqlx::query_scalar("SELECT id FROM chunks")
        .fetch_all(&pool)
        .await
        .unwrap();
    let edit: Value = json!({ "id": id, "expected_revision": 1, "fields": { "done": true } });

    output(call(&client, "update_node", edit).await);

    let node: Value = read(&client, &id).await;
    assert_eq!(node["fields"], json!({ "done": true }));
    assert_eq!(node["body"], "Service");
    let surviving_chunks_sql: &str = "SELECT count(*) FROM chunks WHERE id = ANY($1)";
    let kept: i64 = count(
        &pool,
        sqlx::query_scalar(surviving_chunks_sql).bind(&before),
    )
    .await;
    assert_eq!(usize::try_from(kept).unwrap(), before.len());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn edit_of_fields_alone_retries_a_failed_embedding(pool: PgPool) {
    let client: Client = connect_with_tasks(pool.clone()).await;
    let id: Value = create_task(&client).await;
    let embedder: Arc<SwitchEmbedder> = Arc::default();
    embedder.0.store(true, Ordering::SeqCst);
    embed_with(&pool, embedder.clone()).await;
    assert_eq!(
        read(&client, &id).await["embedding_status"]["state"],
        "failed"
    );
    let edit: Value = json!({ "id": id, "expected_revision": 1, "fields": { "done": true } });

    let updated: Value = output(call(&client, "update_node", edit).await);

    assert_eq!(updated["embedding_status"]["state"], "pending");
    embedder.0.store(false, Ordering::SeqCst);
    embed_with(&pool, embedder).await;
    assert_eq!(
        read(&client, &id).await["embedding_status"]["state"],
        "ready"
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn fields_left_out_of_an_edit_stay(pool: PgPool) {
    let client: Client = connect_with_tasks(pool).await;
    let id: Value = create_task(&client).await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "title": "Heater" });

    output(call(&client, "update_node", edit).await);

    assert_eq!(read(&client, &id).await["fields"], json!({ "done": false }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn text_and_fields_of_one_edit_are_saved_together_or_not_at_all(pool: PgPool) {
    let client: Client = connect_with_tasks(pool).await;
    let id: Value = create_task(&client).await;
    let refused: Value = json!({
        "id": id, "expected_revision": 1, "title": "Heater", "body": "Fixed",
        "fields": { "done": "yes" }
    });

    let message: String = error_text(&call(&client, "update_node", refused).await);

    assert!(message.contains("/done"), "{message}");
    let node: Value = read(&client, &id).await;
    assert_eq!(node["title"], "Boiler");
    assert_eq!(node["body"], "Service");
    assert_eq!(node["fields"], json!({ "done": false }));
    assert_eq!(node["revision"], 1);
    let edit: Value = json!({
        "id": id, "expected_revision": 1, "title": "Heater", "body": "Fixed",
        "fields": { "done": true }
    });

    output(call(&client, "update_node", edit).await);

    let node: Value = read(&client, &id).await;
    assert_eq!(node["title"], "Heater");
    assert_eq!(node["body"], "Fixed");
    assert_eq!(node["fields"], json!({ "done": true }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_fields_change_nothing(pool: PgPool) {
    let client: Client = connect_with_tasks(pool).await;
    let task: Value = create_task(&client).await;
    let note: Value = create_id(&client, "Boiler", "Serviced").await;

    for (id, fields) in [(&task, json!({})), (&note, json!({ "done": true }))] {
        let edit: Value = json!({ "id": id, "expected_revision": 1, "fields": fields });

        let message: String = error_text(&call(&client, "update_node", edit).await);

        assert!(message.contains("invalid `fields`"), "{message}");
        assert_eq!(read(&client, id).await["revision"], 1);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn fields_follow_their_version_through_delete_restore_and_revert(pool: PgPool) {
    let client: Client = connect_with_tasks(pool).await;
    let id: Value = create_task(&client).await;
    for (tool, arguments) in [
        (
            "update_node",
            json!({ "id": id, "expected_revision": 1, "fields": { "done": true } }),
        ),
        ("delete_node", json!({ "id": id, "expected_revision": 2 })),
        ("restore_node", json!({ "id": id, "expected_revision": 3 })),
    ] {
        output(call(&client, tool, arguments).await);
    }
    assert_eq!(read(&client, &id).await["fields"], json!({ "done": true }));
    let back: Value = json!({ "id": id, "expected_revision": 4, "revision": 1 });

    output(call(&client, "revert_node", back).await);

    assert_eq!(read(&client, &id).await["fields"], json!({ "done": false }));
    let earlier: Value = json!({ "id": id, "revision": 2 });
    let history: Value = output(call(&client, "get_history", earlier).await);
    assert_eq!(history["version"]["fields"], json!({ "done": true }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn revert_of_fields_alone_keeps_the_chunks_and_retries_embedding(pool: PgPool) {
    let client: Client = connect_with_tasks(pool.clone()).await;
    let id: Value = create_task(&client).await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "fields": { "done": true } });
    output(call(&client, "update_node", edit).await);
    let embedder: Arc<SwitchEmbedder> = Arc::default();
    embedder.0.store(true, Ordering::SeqCst);
    embed_with(&pool, embedder).await;
    let before: Vec<sqlx::types::Uuid> = sqlx::query_scalar("SELECT id FROM chunks")
        .fetch_all(&pool)
        .await
        .unwrap();
    let back: Value = json!({ "id": id, "expected_revision": 2, "revision": 1 });

    let reverted: Value = output(call(&client, "revert_node", back).await);

    assert_eq!(reverted["embedding_status"]["state"], "pending");
    let surviving_chunks_sql: &str = "SELECT count(*) FROM chunks WHERE id = ANY($1)";
    let kept: i64 = count(
        &pool,
        sqlx::query_scalar(surviving_chunks_sql).bind(&before),
    )
    .await;
    assert_eq!(usize::try_from(kept).unwrap(), before.len());
}
