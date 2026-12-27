//! The chunks without a vector that `search` returns beside its results.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::search_context::context_constants::MAX_RELATED_UNEMBEDDED_CHUNKS;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, output};
use support::{embed, leave_unembedded, long_text};

/// A section long enough to have a chunk of its own.
fn section(heading: &str) -> String {
    format!("# {heading}\n\n{}", long_text())
}

/// A body of one such section under each heading.
fn sections(headings: &[&str]) -> String {
    let sections: Vec<String> = headings
        .iter()
        .map(|h: &&str| -> String { section(h) })
        .collect();
    sections.join("\n\n")
}

async fn create(client: &Client, title: &str, body: &str) -> Value {
    let note: Value = json!({ "title": title, "body": body });
    output(call(client, "create_node", note).await)["id"].clone()
}

async fn link(client: &Client, from: &Value, to: &Value) {
    let edge: Value = json!({ "from": from, "to": to, "relation": "cites" });
    output(call(client, "connect", edge).await);
}

async fn search(client: &Client) -> Value {
    output(call(client, "search", json!({ "query": "boiler" })).await)
}

/// The title, content and `related_by` of each related chunk.
async fn related(client: &Client) -> Vec<(String, String, String)> {
    let found: Value = search(client).await;
    let text = |value: &Value| -> String { value.as_str().unwrap().to_owned() };
    found["related_unembedded_chunks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|chunk: &Value| -> (String, String, String) {
            (
                text(&chunk["title"]),
                text(&chunk["content"]),
                text(&chunk["related_by"]),
            )
        })
        .collect()
}

fn chunk(title: &str, content: &str, related_by: &str) -> (String, String, String) {
    (title.to_owned(), content.to_owned(), related_by.to_owned())
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unembedded_chunk_of_a_result_note_is_returned_with_its_headings(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let id: Value = create(&client, "Boiler", &sections(&["One", "Two"])).await;
    embed(&pool).await;
    leave_unembedded(&pool, "# Two%").await;

    let found: Value = search(&client).await;

    assert_eq!(
        found["related_unembedded_chunks"],
        json!([{
            "node_id": id, "title": "Boiler", "heading_path": ["Two"],
            "content": section("Two"), "related_by": "same_note"
        }])
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn notes_linked_in_either_direction_are_related(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let boiler: Value = create(&client, "Boiler", "Serviced").await;
    embed(&pool).await;
    let cited: Value = create(&client, "Cited", "Invoice").await;
    let citing: Value = create(&client, "Citing", "Reminder").await;
    let further: Value = create(&client, "Further", "Receipt").await;
    create(&client, "Unlinked", "Cake").await;
    link(&client, &boiler, &cited).await;
    link(&client, &citing, &boiler).await;
    link(&client, &cited, &further).await;

    let mut found: Vec<(String, String, String)> = related(&client).await;

    found.sort_unstable();
    assert_eq!(
        found,
        [
            chunk("Cited", "Invoice", "linked_note"),
            chunk("Citing", "Reminder", "linked_note")
        ]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn chunks_of_result_notes_come_before_linked_ones_up_to_the_cap(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let boiler: Value = create(&client, "Boiler", &sections(&["A", "B", "C", "D"])).await;
    embed(&pool).await;
    leave_unembedded(&pool, "# B%").await;
    leave_unembedded(&pool, "# C%").await;
    leave_unembedded(&pool, "# D%").await;
    let headings: Vec<String> = (0..MAX_RELATED_UNEMBEDDED_CHUNKS)
        .map(|i: u32| -> String { format!("E{i}") })
        .collect();
    let headings: Vec<&str> = headings.iter().map(String::as_str).collect();
    let linked: Value = create(&client, "Linked", &sections(&headings)).await;
    link(&client, &linked, &boiler).await;

    let found: Vec<(String, String, String)> = related(&client).await;

    let own = ["B", "C", "D"]
        .map(|h: &str| -> (String, String, String) { chunk("Boiler", &section(h), "same_note") });
    let others = headings.iter().map(|h: &&str| -> (String, String, String) {
        chunk("Linked", &section(h), "linked_note")
    });
    let expected: Vec<(String, String, String)> = own
        .into_iter()
        .chain(others)
        .take(MAX_RELATED_UNEMBEDDED_CHUNKS as usize)
        .collect();
    assert_eq!(found, expected);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn linked_chunks_follow_the_order_of_the_results(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let best: Value = create(&client, "Boiler", "Boiler boiler").await;
    let other: Value = create(&client, "Cake", "Eggs").await;
    embed(&pool).await;
    let second: Value = create(&client, "By other", "Flour").await;
    let first: Value = create(&client, "By best", "Invoice").await;
    link(&client, &other, &second).await;
    link(&client, &best, &first).await;

    let found: Vec<(String, String, String)> = related(&client).await;

    assert_eq!(
        found,
        [
            chunk("By best", "Invoice", "linked_note"),
            chunk("By other", "Flour", "linked_note")
        ]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn chunk_related_in_several_ways_is_returned_once(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let first: Value = create(&client, "Boiler", &sections(&["A", "B"])).await;
    let second: Value = create(&client, "Boiler too", &sections(&["C", "D"])).await;
    embed(&pool).await;
    leave_unembedded(&pool, "# B%").await;
    let shared: Value = create(&client, "Shared", "Invoice").await;
    link(&client, &first, &second).await;
    link(&client, &first, &shared).await;
    link(&client, &second, &shared).await;

    let found: Vec<(String, String, String)> = related(&client).await;

    assert_eq!(
        found,
        [
            chunk("Boiler", &section("B"), "same_note"),
            chunk("Shared", "Invoice", "linked_note")
        ]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn deleted_notes_and_connections_are_left_out(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let boiler: Value = create(&client, "Boiler", "Serviced").await;
    embed(&pool).await;
    let gone: Value = create(&client, "Gone", "Invoice").await;
    let parted: Value = create(&client, "Parted", "Reminder").await;
    link(&client, &boiler, &gone).await;
    link(&client, &boiler, &parted).await;
    let delete: Value = json!({ "id": gone, "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);
    let edge: Value = json!({ "from": boiler, "to": parted, "relation": "cites" });
    output(call(&client, "disconnect", edge).await);

    assert!(related(&client).await.is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn nothing_is_related_when_nothing_is_found(pool: PgPool) {
    let client: Client = connect(pool).await;
    let first: Value = create(&client, "Boiler", "Serviced").await;
    let second: Value = create(&client, "Cake", "Eggs").await;
    link(&client, &first, &second).await;

    let found: Value = search(&client).await;

    assert_eq!(found["results"], json!([]));
    assert_eq!(found["related_unembedded_chunks"], json!([]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn chunk_with_a_vector_of_another_model_is_related(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let boiler: Value = create(&client, "Boiler", "Serviced").await;
    let older: Value = create(&client, "Older", "Invoice").await;
    embed(&pool).await;
    link(&client, &boiler, &older).await;
    sqlx::query("UPDATE chunks SET model = 'older-model' WHERE content = 'Invoice'")
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(
        related(&client).await,
        [chunk("Older", "Invoice", "linked_note")]
    );
}
