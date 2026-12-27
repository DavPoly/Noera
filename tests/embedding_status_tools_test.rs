//! The tools that say which notes `search` cannot find yet.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use noera::graph::embedding_status::status_constants::MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, output};
use support::{SwitchEmbedder, embed, embed_with};

async fn create(client: &Client, title: &str) -> Value {
    let note: Value = json!({ "title": title, "body": "Serviced" });
    output(call(client, "create_node", note).await)
}

async fn search(client: &Client) -> Value {
    output(call(client, "search", json!({ "query": "boiler" })).await)
}

async fn status(client: &Client, id: &Value) -> Value {
    let note: Value = output(call(client, "get_node", json!({ "id": id })).await);
    note["embedding_status"].clone()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn tools_report_a_note_as_pending_until_it_is_embedded(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;

    let created: Value = create(&client, "Boiler").await;
    let edit: Value = json!({ "id": created["id"], "expected_revision": 1, "body": "Fixed" });
    let updated: Value = output(call(&client, "update_node", edit).await);

    let pending: Value = json!({ "state": "pending", "reason": null });
    assert_eq!(created["embedding_status"], pending);
    assert_eq!(updated["embedding_status"], pending);
    assert_eq!(status(&client, &created["id"]).await, pending);
    let listed: Value = json!({
        "notes": [{ "id": created["id"], "title": "Boiler", "state": "pending",
                    "reason": null }],
        "total": 1
    });
    assert_eq!(search(&client).await["not_fully_embedded"], listed);

    embed(&pool).await;

    let found: Value = search(&client).await;
    assert_eq!(
        found["not_fully_embedded"],
        json!({ "notes": [], "total": 0 })
    );
    assert_eq!(status(&client, &created["id"]).await["state"], "ready");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn tools_report_a_failed_note_with_its_reason_first(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let failed: Value = create(&client, "Boiler").await;
    let embedder: Arc<SwitchEmbedder> = Arc::default();
    embedder.0.store(true, Ordering::SeqCst);
    embed_with(&pool, embedder).await;
    let waiting: Value = create(&client, "Cake").await;

    let failure: Value = status(&client, &failed["id"]).await;
    let found: Value = search(&client).await;

    assert_eq!(failure["state"], "failed");
    let reason: &str = failure["reason"].as_str().unwrap();
    assert!(reason.contains("switched off"), "{reason}");
    assert_eq!(
        found["not_fully_embedded"]["notes"],
        json!([
            { "id": failed["id"], "title": "Boiler", "state": "failed", "reason": reason },
            { "id": waiting["id"], "title": "Cake", "state": "pending", "reason": null }
        ])
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn list_of_notes_not_embedded_is_capped_and_leaves_out_deleted_ones(pool: PgPool) {
    let client: Client = connect(pool).await;
    let deleted: Value = create(&client, "Gone").await;
    let delete: Value = json!({ "id": deleted["id"], "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);
    for _ in 0..=MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES {
        create(&client, "Boiler").await;
    }

    let listed: Value = search(&client).await["not_fully_embedded"].clone();

    let notes: &Vec<Value> = listed["notes"].as_array().unwrap();
    assert_eq!(notes.len(), MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES as usize);
    assert_eq!(listed["total"], MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES + 1);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn vector_of_another_model_is_not_reported_as_ready(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let created: Value = create(&client, "Boiler").await;
    embed(&pool).await;
    sqlx::query("UPDATE chunks SET model = 'older-model'")
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(status(&client, &created["id"]).await["state"], "pending");
    assert_eq!(search(&client).await["not_fully_embedded"]["total"], 1);

    embed(&pool).await;

    assert_eq!(status(&client, &created["id"]).await["state"], "ready");
}
