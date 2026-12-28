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

async fn list(client: &Client, arguments: Value) -> Value {
    output(call(client, "list_skills", arguments).await)
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skills_are_listed_by_name_with_their_live_links(pool: PgPool) {
    let client: Client = connect(pool).await;
    let rust: Value = skill(&client, "Rust", json!({ "kind": "tool", "level": 4 })).await;
    let cooking: Value = skill(&client, "Cooking", json!({ "kind": "soft" })).await;
    let gone: Value = skill(&client, "Gone", json!({ "kind": "soft" })).await;
    let job: Value = create_id(&client, "Job", "").await;
    let old: Value = create_id(&client, "Old job", "").await;
    for (node_id, relation) in [(&job, "used"), (&job, "taught"), (&old, "used")] {
        let link: Value = json!({ "skill_id": rust, "node_id": node_id, "relation": relation,
            "start": "2027" });
        output(call(&client, "link_skill", link).await);
    }
    let unlinked: Value = json!({ "skill_id": rust, "node_id": job, "relation": "taught" });
    output(call(&client, "unlink_skill", unlinked).await);
    for id in [&old, &gone] {
        let node: Value = json!({ "id": id, "expected_revision": 1 });
        output(call(&client, "delete_node", node).await);
    }

    let listed: Value = list(&client, json!({})).await;

    let link: Value = json!({ "node_id": job, "type": "note", "title": "Job",
        "relation": "used", "start": "2027", "end": null, "proof": null });
    let first: Value = json!({ "id": cooking, "name": "Cooking", "kind": "soft",
        "level": null, "links": [], "total_links": 0 });
    let second: Value = json!({ "id": rust, "name": "Rust", "kind": "tool", "level": 4,
        "links": [link], "total_links": 1 });
    assert_eq!(listed, json!({ "skills": [first, second], "total": 2 }));
    for (arguments, skills, total) in [
        (json!({ "offset": 1 }), json!([second]), 2),
        (json!({ "offset": 2 }), json!([]), 2),
        (
            json!({ "skill_id": cooking, "offset": 1 }),
            json!([first]),
            1,
        ),
        (json!({ "skill_id": gone }), json!([]), 0),
        (json!({ "skill_id": job }), json!([]), 0),
    ] {
        let page: Value = list(&client, arguments).await;

        assert_eq!(page, json!({ "skills": skills, "total": total }));
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn latest_links_are_kept_up_to_the_cap(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let rust: Value = skill(&client, "Rust", json!({ "kind": "tool" })).await;
    // Each job is linked a second after the one numbered before it.
    sqlx::query(
        "WITH jobs AS (INSERT INTO nodes (node_type, title, body) \
         SELECT 'note', number::text, '' FROM generate_series(1, 6) AS number \
         RETURNING id, title) \
         INSERT INTO skill_links (skill_id, node_id, relation, created_at) \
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
        let listed: Value = list(&client, arguments).await;

        let skill: &Value = &listed["skills"][0];
        let titles: Vec<&str> = skill["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|link: &Value| -> &str { link["title"].as_str().unwrap() })
            .collect();
        assert_eq!(titles, shown);
        assert_eq!(skill["total_links"], 6);
    }
}
