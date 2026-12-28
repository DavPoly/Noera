//! The tools that link and unlink skills, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, create_id, error_text, output};
use support::node_types::node_of;

/// Arguments that link a newly saved skill to a newly saved note.
async fn skill_and_note(client: &Client) -> Value {
    let skill: Value = node_of("skill", &json!({ "kind": "tool" }));
    let skill_id: Value = output(call(client, "create_node", skill).await)["id"].clone();
    let node_id: Value = create_id(client, "Job", "").await;
    json!({ "skill_id": skill_id, "node_id": node_id, "relation": "used" })
}

/// The one stored link: start, end, proof and whether it is removed.
async fn stored(pool: &PgPool) -> (Option<String>, Option<String>, Option<String>, bool) {
    sqlx::query_as("SELECT start_date, end_date, proof, deleted_at IS NOT NULL FROM skill_links")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn linking_again_replaces_the_details_and_restores_the_link(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let key: Value = skill_and_note(&client).await;
    let mut first: Value = key.clone();
    first["start"] = json!("2027-03");
    first["end"] = json!("2020");
    first["proof"] = json!(" shipped it ");

    let linked: Value = output(call(&client, "link_skill", first.clone()).await);
    let unlinked: Value = output(call(&client, "unlink_skill", key.clone()).await);

    first["proof"] = json!("shipped it");
    assert_eq!((linked, unlinked), (first, key.clone()));
    assert!(stored(&pool).await.3);
    let mut second: Value = key.clone();
    second["end"] = json!("2028-02-29");

    output(call(&client, "link_skill", second).await);

    let end: Option<String> = Some("2028-02-29".to_owned());
    assert_eq!(stored(&pool).await, (None, end, None, false));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn bad_link_is_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let key: Value = skill_and_note(&client).await;

    for (field, value, expected) in [
        ("skill_id", key["node_id"].clone(), "itself"),
        ("node_id", json!("not-an-id"), "`node_id` id"),
        (
            "node_id",
            json!("00000000-0000-0000-0000-000000000000"),
            "`node_id` id",
        ),
        ("relation", json!("liked"), "unknown variant"),
        ("start", json!("2027-02-29"), "start must be a date"),
        ("end", json!("2027\0"), "end must be a date"),
        ("proof", json!("  "), "blank"),
        ("proof", json!("a\0"), "NUL"),
        ("proof", json!("é".repeat(501)), "at most 500"),
        ("extra", json!(1), "unknown field `extra`"),
    ] {
        let mut arguments: Value = key.clone();
        arguments[field] = value;

        let message: String = error_text(&call(&client, "link_skill", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn only_a_live_skill_is_linked_to_a_live_node(pool: PgPool) {
    let client: Client = connect(pool).await;
    let key: Value = skill_and_note(&client).await;
    let note: Value = create_id(&client, "Other", "").await;
    let mut not_a_skill: Value = key.clone();
    not_a_skill["skill_id"] = note;

    let message: String = error_text(&call(&client, "link_skill", not_a_skill).await);

    assert!(message.contains("not a skill"), "{message}");
    let message: String = error_text(&call(&client, "unlink_skill", key.clone()).await);
    assert!(message.contains("not linked"), "{message}");
    let node: Value = json!({ "id": key["node_id"], "expected_revision": 1 });
    output(call(&client, "delete_node", node).await);
    let message: String = error_text(&call(&client, "link_skill", key).await);
    assert!(message.contains("`node_id` node is deleted"), "{message}");
}
