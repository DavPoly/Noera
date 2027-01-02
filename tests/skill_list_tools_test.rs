//! The tool that lists skills, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, create_id, output};

/// Saves a skill and returns its id.
async fn skill(client: &Client, name: &str, fields: Value) -> Value {
    let node: Value = json!({ "type": "skill", "title": name, "body": "", "fields": fields });
    output(call(client, "create_node", node).await)["id"].clone()
}

/// Calls `list_skills` and returns its output.
async fn list_skills(client: &Client, arguments: Value) -> Value {
    output(call(client, "list_skills", arguments).await)
}

/// Saves two skills, not in name order, and returns their ids: Rust, then Cooking.
async fn rust_and_cooking(client: &Client) -> (Value, Value) {
    let rust: Value = skill(
        client,
        "Rust",
        json!({ "kind": "tool", "level": "advanced" }),
    )
    .await;
    let cooking: Value = skill(client, "Cooking", json!({ "kind": "soft" })).await;
    (rust, cooking)
}

/// The names of the skills on a page, and the total.
fn names_and_total(page: &Value) -> (Vec<&str>, &Value) {
    let names: Vec<&str> = page["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|listed: &Value| -> &str { listed["name"].as_str().unwrap() })
        .collect();
    (names, &page["total"])
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skills_are_listed_by_name_with_their_live_mappings(pool: PgPool) {
    let client: Client = connect(pool).await;
    let (rust, cooking): (Value, Value) = rust_and_cooking(&client).await;
    let job: Value = create_id(&client, "Job", "").await;
    let old: Value = create_id(&client, "Old job", "").await;
    for (node_id, relation) in [(&job, "used"), (&job, "taught"), (&old, "used")] {
        let edge: Value = json!({ "from": rust, "to": node_id, "relation": relation,
            "start": "2027" });
        output(call(&client, "connect", edge).await);
    }
    let removed: Value = json!({ "from": rust, "to": job, "relation": "taught" });
    output(call(&client, "disconnect", removed).await);
    // Neither another relation nor a connection towards the skill is a mapping.
    for (from, to, relation) in [(&rust, &job, "cites"), (&job, &rust, "cites")] {
        let edge: Value = json!({ "from": from, "to": to, "relation": relation });
        output(call(&client, "connect", edge).await);
    }
    let deleted: Value = json!({ "id": old, "expected_revision": 1 });
    output(call(&client, "delete_node", deleted).await);

    let listed: Value = list_skills(&client, json!({})).await;

    let mapping: Value = json!({ "node_id": job, "type": "note", "title": "Job",
        "relation": "used", "start": "2027", "end": null, "note": null });
    let first: Value = json!({ "id": cooking, "name": "Cooking", "kind": "soft",
        "level": null, "mappings": [], "total_mappings": 0 });
    let second: Value = json!({ "id": rust, "name": "Rust", "kind": "tool", "level": "advanced",
        "mappings": [mapping], "total_mappings": 1 });
    assert_eq!(listed, json!({ "skills": [first, second], "total": 2 }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn offset_skips_skills_and_the_total_counts_all(pool: PgPool) {
    let client: Client = connect(pool).await;
    rust_and_cooking(&client).await;

    for (offset, names) in [(1, ["Rust"].as_slice()), (2, &[])] {
        let page: Value = list_skills(&client, json!({ "offset": offset })).await;

        assert_eq!(names_and_total(&page), (names.to_vec(), &json!(2)));
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_id_picks_one_live_skill_and_ignores_the_offset(pool: PgPool) {
    let client: Client = connect(pool).await;
    let (rust, cooking): (Value, Value) = rust_and_cooking(&client).await;
    let note: Value = create_id(&client, "Job", "").await;
    let deleted: Value = json!({ "id": cooking, "expected_revision": 1 });
    output(call(&client, "delete_node", deleted).await);
    let unknown: Value = json!("00000000-0000-0000-0000-000000000000");

    for (skill_id, names) in [
        (rust, ["Rust"].as_slice()),
        (cooking, &[]),
        (note, &[]),
        (unknown, &[]),
    ] {
        let arguments: Value = json!({ "skill_id": skill_id, "offset": 1 });

        let page: Value = list_skills(&client, arguments).await;

        assert_eq!(
            names_and_total(&page),
            (names.to_vec(), &json!(names.len()))
        );
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn kind_or_level_of_the_user_type_is_listed_as_null(pool: PgPool) {
    sqlx::query("UPDATE node_types SET field_schema = $1 WHERE name = 'skill'")
        .bind(json!({ "type": "object" }))
        .execute(&pool)
        .await
        .unwrap();
    let client: Client = connect(pool).await;
    for (name, fields) in [
        ("A", json!({ "kind": "art", "level": 4 })),
        ("B", json!({})),
    ] {
        skill(&client, name, fields).await;
    }

    let page: Value = list_skills(&client, json!({})).await;

    assert_eq!(page["total"], 2);
    assert_eq!(page["skills"][0]["kind"], json!(null));
    assert_eq!(page["skills"][0]["level"], json!(null));
    assert_eq!(page["skills"][1]["kind"], json!(null));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn latest_mappings_are_kept_up_to_the_cap(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let rust: Value = skill(&client, "Rust", json!({ "kind": "tool" })).await;
    // Each job is mapped a second after the one numbered before it.
    sqlx::query("INSERT INTO edge_types (name) VALUES ('used')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "WITH jobs AS (INSERT INTO nodes (node_type, title, body) \
         SELECT 'note', number::text, '' FROM generate_series(1, 6) AS number \
         RETURNING id, title) \
         INSERT INTO edges (source_id, target_id, relation, created_at) \
         SELECT $1::uuid, id, 'used', now() + title::int * interval '1 second' FROM jobs",
    )
    .bind(rust.as_str().unwrap())
    .execute(&pool)
    .await
    .unwrap();

    for (arguments, shown) in [
        (json!({}), ["6", "5", "4", "3", "2"].as_slice()),
        (json!({ "skill_id": rust }), &["6", "5", "4", "3", "2", "1"]),
    ] {
        let listed: Value = list_skills(&client, arguments).await;

        let first: &Value = &listed["skills"][0];
        let titles: Vec<&str> = first["mappings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|mapping: &Value| -> &str { mapping["title"].as_str().unwrap() })
            .collect();
        assert_eq!(titles, shown);
        assert_eq!(first["total_mappings"], 6);
    }
}
