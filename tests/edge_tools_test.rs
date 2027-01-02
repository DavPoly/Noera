//! The connection tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, create_id, error_text, output};
use support::node_types::node_of;

/// Arguments that connect two newly saved notes.
async fn two_notes(client: &Client) -> Value {
    let mut ids: Vec<Value> = Vec::new();
    for title in ["A", "B"] {
        let note: Value = json!({ "title": title, "body": "" });
        ids.push(output(call(client, "create_node", note).await)["id"].clone());
    }
    json!({ "from": ids[0], "to": ids[1], "relation": "cites" })
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connect_returns_the_connection_with_its_trimmed_note(pool: PgPool) {
    let client: Client = connect(pool).await;
    let mut arguments: Value = two_notes(&client).await;
    arguments["note"] = json!(" why ");

    let connected: Value = output(call(&client, "connect", arguments.clone()).await);

    arguments["note"] = json!("why");
    arguments["start"] = json!(null);
    arguments["end"] = json!(null);
    assert_eq!(connected, arguments);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn disconnect_returns_the_connection(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    output(call(&client, "connect", ends.clone()).await);

    let disconnected: Value = output(call(&client, "disconnect", ends.clone()).await);

    assert_eq!(disconnected, ends);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn restore_connection_returns_the_note_and_dates(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    let mut arguments: Value = ends.clone();
    arguments["note"] = json!("why");
    arguments["start"] = json!("2027-03");
    arguments["end"] = json!("2020");
    let connected: Value = output(call(&client, "connect", arguments).await);
    output(call(&client, "disconnect", ends.clone()).await);

    let restored: Value = output(call(&client, "restore_connection", ends.clone()).await);
    let message: String = error_text(&call(&client, "restore_connection", ends).await);

    assert_eq!(restored, connected);
    assert!(message.contains("already connected"), "{message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn update_connection_replaces_all_details_and_keeps_the_old_row(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let mut arguments: Value = two_notes(&client).await;
    arguments["note"] = json!("old");
    arguments["start"] = json!("2027");
    output(call(&client, "connect", arguments.clone()).await);
    arguments["note"] = json!(null);
    arguments["start"] = json!(null);
    arguments["end"] = json!("2028");

    let updated: Value = output(call(&client, "update_connection", arguments.clone()).await);

    let mut expected: Value = arguments;
    expected["replaced"] = json!({ "note": "old", "start": "2027", "end": null });
    assert_eq!(updated, expected);
    let live: Vec<bool> =
        sqlx::query_scalar("SELECT deleted_at IS NULL FROM edges ORDER BY created_at")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(live, [false, true]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn update_connection_is_refused_without_a_live_connection_and_ends(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    let unconnected: String = error_text(&call(&client, "update_connection", ends.clone()).await);
    output(call(&client, "connect", ends.clone()).await);
    let delete: Value = json!({ "id": ends["to"], "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);
    let deleted: String = error_text(&call(&client, "update_connection", ends).await);

    assert!(unconnected.contains("not connected"), "{unconnected}");
    assert!(deleted.contains("`to` node is deleted"), "{deleted}");
}

/// Saves a skill and returns its id.
async fn skill_id(client: &Client) -> Value {
    let skill: Value = node_of("skill", &json!({ "kind": "tool" }));
    output(call(client, "create_node", skill).await)["id"].clone()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_relation_that_ends_at_the_skill_is_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let note: Value = create_id(&client, "Job", "").await;
    let skill: Value = skill_id(&client).await;

    for relation in ["used", "learned", "taught"] {
        let arguments: Value = json!({ "from": note, "to": skill, "relation": relation });
        for tool in ["connect", "update_connection", "restore_connection"] {
            let message: String = error_text(&call(&client, tool, arguments.clone()).await);

            assert!(message.contains("swap `from` and `to`"), "{message}");
        }
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn only_skill_relations_must_start_at_the_skill(pool: PgPool) {
    let client: Client = connect(pool).await;
    let note: Value = create_id(&client, "Job", "").await;
    let other: Value = create_id(&client, "Other", "").await;
    let skill: Value = skill_id(&client).await;
    let second: Value = skill_id(&client).await;

    for (from, to, relation) in [
        (&skill, &note, "used"),
        (&skill, &second, "taught"),
        (&note, &other, "learned"),
        (&note, &skill, "cites"),
    ] {
        let arguments: Value = json!({ "from": from, "to": to, "relation": relation });

        output(call(&client, "connect", arguments).await);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn neighbors_shows_the_skills_used_at_a_note(pool: PgPool) {
    let client: Client = connect(pool).await;
    let note: Value = create_id(&client, "Job", "").await;
    let skill: Value = skill_id(&client).await;
    let arguments: Value = json!({ "from": skill, "to": note, "relation": "used" });
    output(call(&client, "connect", arguments).await);

    let found: Value = output(call(&client, "neighbors", json!({ "id": note })).await);

    let neighbor: &Value = &found["neighbors"][0];
    assert_eq!(
        (&neighbor["id"], &neighbor["type"]),
        (&skill, &json!("skill"))
    );
    assert_eq!(neighbor["connection"]["relation"], "used");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn relation_names_are_listed_with_the_types(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    output(call(&client, "connect", ends).await);

    let listed: Value = output(call(&client, "list_types_and_relations", json!({})).await);

    assert_eq!(listed["relations"], json!(["cites"]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_end_is_named(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for end in ["from", "to"] {
        let mut arguments: Value = ends.clone();
        arguments[end] = json!("not-an-id");

        let message: String = error_text(&call(&client, "connect", arguments).await);

        assert!(message.contains(&format!("`{end}` id")), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn broken_rules_are_reported_as_tool_errors(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for (field, value, expected) in [
        ("to", ends["from"].clone(), "itself"),
        ("relation", json!("Depends on"), "relation must"),
        ("note", json!("  "), "blank"),
        ("start", json!("2027-13"), "start must be a date"),
        ("end", json!("soon"), "end must be a date"),
    ] {
        let mut arguments: Value = ends.clone();
        arguments[field] = value;

        let message: String = error_text(&call(&client, "connect", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_disconnection_is_reported_as_a_tool_error(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    let message: String = error_text(&call(&client, "disconnect", ends).await);

    assert!(message.contains("not connected"), "{message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_arguments_are_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let mut arguments: Value = two_notes(&client).await;
    arguments["extra"] = json!(1);

    for tool in [
        "connect",
        "update_connection",
        "disconnect",
        "restore_connection",
    ] {
        let message: String = error_text(&call(&client, tool, arguments.clone()).await);

        assert!(message.contains("unknown field `extra`"), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn neighbors_returns_each_node_with_the_connection_to_it(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    let mut dated: Value = ends.clone();
    dated["start"] = json!("2027");
    dated["end"] = json!("2028-02-29");
    let connection: Value = output(call(&client, "connect", dated).await);

    let arguments: Value = json!({ "id": ends["to"] });
    let found: Value = output(call(&client, "neighbors", arguments).await);

    let neighbor: Value = json!({
        "id": ends["from"], "type": "note", "title": "A", "distance": 1,
        "connection": connection,
    });
    assert_eq!(found, json!({ "neighbors": [neighbor], "total": 1 }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn bad_neighbors_input_is_reported_as_a_tool_error(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for (field, value, expected) in [
        ("id", json!("not-an-id"), "no node has this id"),
        ("depth", json!(4), "depth must be between 1 and 3"),
        ("relation", json!("cites"), "unknown field `relation`"),
        ("extra", json!(1), "unknown field `extra`"),
    ] {
        let mut arguments: Value = json!({ "id": ends["from"] });
        arguments[field] = value;

        let message: String = error_text(&call(&client, "neighbors", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}
