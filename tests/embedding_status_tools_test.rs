//! The tools that say which notes `search` cannot find yet.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use noera::graph::embedding_status::status_constants::{
    DEFAULT_NOT_FULLY_EMBEDDED_PAGE, MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES,
    MAX_NOT_FULLY_EMBEDDED_PAGE,
};
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};
use support::{SwitchEmbedder, embed, embed_with};

async fn create(client: &Client, title: &str) -> Value {
    let note: Value = json!({ "title": title, "body": "Serviced" });
    output(call(client, "create_node", note).await)
}

async fn page(client: &Client, arguments: Value) -> Value {
    output(call(client, "list_not_fully_embedded", arguments).await)
}

fn titles(page: &Value) -> Vec<&str> {
    page["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note: &Value| -> &str { note["title"].as_str().unwrap() })
        .collect()
}

async fn fail(pool: &PgPool, title: &str) {
    sqlx::query(
        "UPDATE chunks SET embed_error = 'switched off' \
         WHERE node_id IN (SELECT id FROM nodes WHERE title = $1)",
    )
    .bind(title)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn pages_list_failed_notes_first_then_the_latest_change(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let old: Value = create(&client, "Old failure").await;
    for title in ["Older", "Newer failure", "Newest"] {
        create(&client, title).await;
    }
    fail(&pool, "Old failure").await;
    fail(&pool, "Newer failure").await;

    let first: Value = page(&client, json!({ "limit": 3 })).await;
    let last: Value = page(&client, json!({ "limit": 3, "offset": 3 })).await;

    assert_eq!(titles(&first), ["Newer failure", "Old failure", "Newest"]);
    assert_eq!(
        first["notes"][1],
        json!({ "id": old["id"], "title": "Old failure", "state": "failed",
                "reason": "switched off" })
    );
    assert_eq!(first["notes"][2]["state"], "pending");
    assert_eq!(first["notes"][2]["reason"], Value::Null);
    assert_eq!(
        (&first["total"], &first["offset"], &first["next_offset"]),
        (&json!(4), &json!(0), &json!(3))
    );
    assert_eq!(titles(&last), ["Older"]);
    assert_eq!(
        (&last["total"], &last["offset"], &last["next_offset"]),
        (&json!(4), &json!(3), &Value::Null)
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn notes_changed_at_the_same_time_are_ordered_by_id(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let mut ids: Vec<String> = Vec::new();
    for _ in 0..4 {
        let created: Value = create(&client, "Boiler").await;
        ids.push(created["id"].as_str().unwrap().to_owned());
    }
    sqlx::query("UPDATE nodes SET updated_at = now()")
        .execute(&pool)
        .await
        .unwrap();

    let mut listed: Vec<String> = Vec::new();
    for offset in 0..4 {
        let one: Value = page(&client, json!({ "limit": 1, "offset": offset })).await;
        listed.push(one["notes"][0]["id"].as_str().unwrap().to_owned());
    }

    ids.sort_unstable();
    assert_eq!(listed, ids);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn offset_past_the_end_still_reports_the_total(pool: PgPool) {
    let client: Client = connect(pool).await;
    create(&client, "Boiler").await;

    for offset in [1, u32::MAX] {
        let empty: Value = page(&client, json!({ "offset": offset })).await;

        assert_eq!(
            empty,
            json!({ "notes": [], "total": 1, "offset": offset, "next_offset": null })
        );
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn only_live_notes_without_a_vector_of_the_model_are_listed(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    create(&client, "Older model").await;
    create(&client, "Ready").await;
    embed(&pool).await;
    sqlx::query(
        "UPDATE chunks SET model = 'older-model' \
         WHERE node_id IN (SELECT id FROM nodes WHERE title = 'Older model')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let deleted: Value = create(&client, "Gone").await;
    let delete: Value = json!({ "id": deleted["id"], "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);

    let listed: Value = page(&client, json!({})).await;

    assert_eq!(titles(&listed), ["Older model"]);
    assert_eq!(listed["total"], 1);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn page_holds_the_default_number_of_notes(pool: PgPool) {
    let client: Client = connect(pool).await;
    for _ in 0..=DEFAULT_NOT_FULLY_EMBEDDED_PAGE {
        create(&client, "Boiler").await;
    }

    let listed: Value = page(&client, json!({})).await;

    assert_eq!(
        titles(&listed).len(),
        DEFAULT_NOT_FULLY_EMBEDDED_PAGE as usize
    );
    assert_eq!(listed["next_offset"], DEFAULT_NOT_FULLY_EMBEDDED_PAGE);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn limit_outside_the_range_is_refused(pool: PgPool) {
    let client: Client = connect(pool).await;

    for limit in [0, MAX_NOT_FULLY_EMBEDDED_PAGE + 1] {
        let arguments: Value = json!({ "limit": limit });
        let result: CallToolResult = call(&client, "list_not_fully_embedded", arguments).await;

        let message: String = error_text(&result);
        assert!(message.contains("limit"), "{message}");
    }
    page(&client, json!({ "limit": MAX_NOT_FULLY_EMBEDDED_PAGE })).await;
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
