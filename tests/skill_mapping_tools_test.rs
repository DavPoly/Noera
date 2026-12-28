//! The tools that map, unmap, restore and change skill mappings, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::skills::skill_constants::MAX_PROOF_CHARS;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, create_id, error_text, output};
use support::node_types::node_of;

/// A stored mapping: start, end, proof and whether it is live.
type Row = (Option<String>, Option<String>, Option<String>, bool);

/// Arguments that map a newly saved skill to a newly saved note.
async fn skill_and_note(client: &Client) -> Value {
    let skill: Value = node_of("skill", &json!({ "kind": "tool" }));
    let skill_id: Value = output(call(client, "create_node", skill).await)["id"].clone();
    let node_id: Value = create_id(client, "Job", "").await;
    json!({ "skill_id": skill_id, "node_id": node_id, "relation": "used" })
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn second_mapping_is_refused_and_the_first_stays(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let key: Value = skill_and_note(&client).await;
    let mut first: Value = key.clone();
    first["start"] = json!("2027-03");
    first["end"] = json!("2020");
    first["proof"] = json!(" shipped it ");

    let mapped: Value = output(call(&client, "map_skill", first.clone()).await);
    let message: String = error_text(&call(&client, "map_skill", key).await);

    first["proof"] = json!("shipped it");
    assert_eq!(mapped, first);
    assert!(message.contains("already mapped"), "{message}");
    let stored: (String, String, String) =
        sqlx::query_as("SELECT start_date, end_date, proof FROM skill_mappings")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        stored,
        ("2027-03".into(), "2020".into(), "shipped it".into())
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn update_replaces_the_details_and_keeps_the_old_row(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let mut arguments: Value = skill_and_note(&client).await;
    arguments["start"] = json!("2027");
    arguments["proof"] = json!("old");
    output(call(&client, "map_skill", arguments.clone()).await);
    arguments["start"] = json!(null);
    arguments["end"] = json!("2028");
    arguments["proof"] = json!(null);

    let updated: Value = output(call(&client, "update_skill_mapping", arguments.clone()).await);

    let mut expected: Value = arguments;
    expected["replaced"] = json!({ "start": "2027", "end": null, "proof": "old" });
    assert_eq!(updated, expected);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT start_date, end_date, proof, deleted_at IS NULL FROM skill_mappings \
         ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let old: Row = (Some("2027".into()), None, Some("old".into()), false);
    assert_eq!(rows, [old, (None, Some("2028".into()), None, true)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn mapping_after_unmap_saves_only_what_is_given(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let key: Value = skill_and_note(&client).await;
    let mut detailed: Value = key.clone();
    detailed["proof"] = json!("old");
    output(call(&client, "map_skill", detailed).await);

    let removed: Value = output(call(&client, "unmap_skill", key.clone()).await);
    let message: String = error_text(&call(&client, "unmap_skill", key.clone()).await);
    let mapped: Value = output(call(&client, "map_skill", key.clone()).await);

    assert_eq!(removed, key);
    assert!(message.contains("not mapped"), "{message}");
    assert_eq!(mapped["proof"], json!(null));
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT start_date, end_date, proof, deleted_at IS NULL FROM skill_mappings \
         ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let old: Row = (None, None, Some("old".into()), false);
    assert_eq!(rows, [old, (None, None, None, true)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn restore_brings_back_the_latest_removed_mapping(pool: PgPool) {
    let client: Client = connect(pool).await;
    let key: Value = skill_and_note(&client).await;
    let mut latest: Value = key.clone();
    for proof in ["first", "second"] {
        latest["proof"] = json!(proof);
        output(call(&client, "map_skill", latest.clone()).await);
        output(call(&client, "unmap_skill", key.clone()).await);
    }
    let mut never_removed: Value = key.clone();
    never_removed["relation"] = json!("taught");

    let none: String = error_text(&call(&client, "restore_skill_mapping", never_removed).await);
    let restored: Value = output(call(&client, "restore_skill_mapping", key.clone()).await);
    let live: String = error_text(&call(&client, "restore_skill_mapping", key).await);

    latest["start"] = json!(null);
    latest["end"] = json!(null);
    assert_eq!(restored, latest);
    assert!(none.contains("no removed mapping"), "{none}");
    assert!(live.contains("already mapped"), "{live}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn bad_mapping_is_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let key: Value = skill_and_note(&client).await;

    let too_long: String = format!("at most {MAX_PROOF_CHARS}");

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
        ("proof", json!("é".repeat(MAX_PROOF_CHARS + 1)), &too_long),
        ("extra", json!(1), "unknown field `extra`"),
    ] {
        let mut arguments: Value = key.clone();
        arguments[field] = value;

        let message: String = error_text(&call(&client, "map_skill", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
    for tool in ["unmap_skill", "restore_skill_mapping"] {
        let mut arguments: Value = key.clone();
        arguments["proof"] = json!("a");

        let message: String = error_text(&call(&client, tool, arguments).await);

        assert!(message.contains("unknown field `proof`"), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn only_a_live_skill_is_mapped_to_a_live_node(pool: PgPool) {
    let client: Client = connect(pool).await;
    let key: Value = skill_and_note(&client).await;
    let note: Value = create_id(&client, "Other", "").await;
    let mut not_a_skill: Value = key.clone();
    not_a_skill["skill_id"] = note;

    let message: String = error_text(&call(&client, "map_skill", not_a_skill).await);

    assert!(message.contains("not a skill"), "{message}");
    let message: String = error_text(&call(&client, "update_skill_mapping", key.clone()).await);
    assert!(message.contains("not mapped"), "{message}");
    output(call(&client, "map_skill", key.clone()).await);
    let node: Value = json!({ "id": key["node_id"], "expected_revision": 1 });
    output(call(&client, "delete_node", node).await);
    for tool in ["map_skill", "update_skill_mapping", "restore_skill_mapping"] {
        let message: String = error_text(&call(&client, tool, key.clone()).await);
        assert!(message.contains("`node_id` node is deleted"), "{message}");
    }
    // A mapping can still be removed once its node is deleted.
    output(call(&client, "unmap_skill", key).await);
}
