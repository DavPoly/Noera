//! To-dos and web links, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::fields::field_validation::check_schema;
use noera::graph::node_types::type_model::NodeType;
use noera::graph::node_types::type_service::TypeService;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

/// Saves a to-do with these fields and returns its id.
async fn create_todo(client: &Client, title: &str, fields: Value) -> Value {
    let todo: Value = json!({ "type": "todo", "title": title, "body": "", "fields": fields });
    output(call(client, "create_node", todo).await)["id"].clone()
}

/// The titles that `list_todos` answers to these arguments, in order.
async fn titles(client: &Client, arguments: Value) -> Vec<String> {
    let listed: Value = output(call(client, "list_todos", arguments).await);
    listed["todos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|todo: &Value| -> String { todo["title"].as_str().unwrap().to_owned() })
        .collect()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn seeded_schemas_pass_the_schema_check(pool: PgPool) {
    let types: Vec<NodeType> = TypeService::new(pool).list().await.unwrap();

    for name in ["link", "todo"] {
        let seeded: &NodeType = types
            .iter()
            .find(|node_type: &&NodeType| -> bool { node_type.name == name })
            .unwrap();

        check_schema(seeded.field_schema.as_ref().unwrap()).unwrap();
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_gives_a_schema_only_to_a_type_without_one(pool: PgPool) {
    let own_schema: Value = json!({ "type": "object" });
    // The types as a user may have defined them before the migration.
    sqlx::query("UPDATE node_types SET field_schema = NULL WHERE name = 'todo'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE node_types SET field_schema = $1 WHERE name = 'link'")
        .bind(&own_schema)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!("../migrations/0007_todo_link_types.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let types: Vec<NodeType> = TypeService::new(pool).list().await.unwrap();
    let schema_of = |name: &str| -> Option<Value> {
        types
            .iter()
            .find(|node_type: &&NodeType| -> bool { node_type.name == name })
            .unwrap()
            .field_schema
            .clone()
    };
    assert_eq!(schema_of("todo").unwrap()["required"], json!(["status"]));
    assert_eq!(schema_of("link"), Some(own_schema));
}

/// The schema of the type with this name.
async fn schema_of(pool: &PgPool, name: &str) -> Value {
    sqlx::query_scalar("SELECT field_schema FROM node_types WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Runs the migration that adds the formats to the seeded schemas.
async fn add_formats(pool: &PgPool) {
    sqlx::raw_sql(include_str!("../migrations/0008_todo_link_formats.sql"))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_adds_formats_to_the_seeded_schemas(pool: PgPool) {
    // The schemas as the previous migration left them.
    sqlx::query("UPDATE node_types SET field_schema = NULL WHERE name IN ('link', 'todo')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0007_todo_link_types.sql"))
        .execute(&pool)
        .await
        .unwrap();

    add_formats(&pool).await;

    let due: Value = schema_of(&pool, "todo").await["properties"]["due"].clone();
    let url: Value = schema_of(&pool, "link").await["properties"]["url"].clone();
    assert_eq!(due["format"], "partial-date");
    assert_eq!(url["format"], "web-url");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_leaves_a_schema_of_the_user_alone(pool: PgPool) {
    let own_schema: Value = json!({
        "type": "object",
        "properties": { "due": { "type": "string" }, "url": { "type": "string" } }
    });
    sqlx::query("UPDATE node_types SET field_schema = $1 WHERE name IN ('link', 'todo')")
        .bind(&own_schema)
        .execute(&pool)
        .await
        .unwrap();

    add_formats(&pool).await;

    assert_eq!(schema_of(&pool, "todo").await, own_schema);
    assert_eq!(schema_of(&pool, "link").await, own_schema);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn listing_is_capped_and_total_counts_all(pool: PgPool) {
    sqlx::query(
        "INSERT INTO nodes (node_type, title, body) \
         SELECT 'todo', 'T' || n, '' FROM generate_series(1, 501) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let client: Client = connect(pool).await;

    let listed: Value = output(call(&client, "list_todos", json!({})).await);

    assert_eq!(listed["todos"].as_array().unwrap().len(), 500);
    assert_eq!(listed["total"], 501);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn todo_updated_to_done_moves_to_the_done_list(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create_todo(&client, "Boiler", json!({ "status": "open" })).await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "fields": { "status": "done" } });

    output(call(&client, "update_node", edit).await);

    assert!(titles(&client, json!({})).await.is_empty());
    assert_eq!(
        titles(&client, json!({ "status": "done" })).await,
        ["Boiler"]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn open_todos_are_listed_by_due_then_newest_change(pool: PgPool) {
    let client: Client = connect(pool).await;
    for (title, due) in [
        ("undated old", None),
        ("day", Some("2027-03-01")),
        ("year", Some("2027")),
        ("undated new", None),
        ("month", Some("2027-03")),
        ("earlier", Some("2026-12-31")),
    ] {
        let mut fields: Value = json!({ "status": "open" });
        if let Some(due) = due {
            fields["due"] = json!(due);
        }
        create_todo(&client, title, fields).await;
    }

    let listed: Vec<String> = titles(&client, json!({})).await;

    assert_eq!(
        listed,
        [
            "earlier",
            "year",
            "month",
            "day",
            "undated new",
            "undated old"
        ]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn status_picks_todos_and_deleted_ones_are_left_out(pool: PgPool) {
    let client: Client = connect(pool).await;
    for status in ["open", "done", "dropped"] {
        create_todo(&client, status, json!({ "status": status })).await;
    }
    let gone: Value = create_todo(&client, "gone", json!({ "status": "open" })).await;
    let delete: Value = json!({ "id": gone, "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);

    for status in ["open", "done", "dropped"] {
        let listed: Vec<String> = titles(&client, json!({ "status": status })).await;

        assert_eq!(listed, [status]);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn listed_todo_has_its_fields_and_revision(pool: PgPool) {
    let client: Client = connect(pool).await;
    let fields: Value = json!({ "status": "open", "due": "2027-03" });
    let id: Value = create_todo(&client, "Boiler", fields).await;

    let listed: Value = output(call(&client, "list_todos", json!({})).await);

    let todo: Value = json!({
        "id": id, "title": "Boiler", "status": "open", "due": "2027-03", "revision": 1
    });
    assert_eq!(listed, json!({ "todos": [todo], "total": 1 }));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn todo_without_fields_is_listed_as_open(pool: PgPool) {
    // As left by a `todo` type that the user defined without these fields.
    sqlx::query("INSERT INTO nodes (node_type, title, body) VALUES ('todo', 'Old', '')")
        .execute(&pool)
        .await
        .unwrap();
    let client: Client = connect(pool).await;

    let listed: Value = output(call(&client, "list_todos", json!({})).await);

    assert_eq!(listed["todos"][0]["status"], Value::Null);
    assert_eq!(listed["todos"][0]["due"], Value::Null);
    assert!(
        titles(&client, json!({ "status": "done" }))
            .await
            .is_empty()
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_status_is_not_listed(pool: PgPool) {
    let client: Client = connect(pool).await;

    let message: String =
        error_text(&call(&client, "list_todos", json!({ "status": "later" })).await);

    assert!(message.contains("later"), "{message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn bad_status_due_or_url_is_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let long_url: String = format!("https://a.example/{}", "a".repeat(2000));

    for (node_type, fields, expected) in [
        ("todo", json!({}), "status"),
        ("todo", json!({ "status": "later" }), "/status"),
        ("todo", json!({ "status": "open", "due": "soon" }), "/due"),
        (
            "todo",
            json!({ "status": "open", "due": "2027-13" }),
            "/due",
        ),
        (
            "todo",
            json!({ "status": "open", "due": "2027-3-1" }),
            "/due",
        ),
        (
            "todo",
            json!({ "status": "open", "due": "2027-02-31" }),
            "/due",
        ),
        (
            "todo",
            json!({ "status": "open", "due": "2027-02-29" }),
            "/due",
        ),
        (
            "link",
            json!({ "url": "https://example.com:bogus" }),
            "/url",
        ),
        ("link", json!({}), "url"),
        ("link", json!({ "url": "ftp://a.example" }), "/url"),
        ("link", json!({ "url": "https://a.example/a b" }), "/url"),
        ("link", json!({ "url": "https://" }), "/url"),
        ("link", json!({ "url": long_url }), "/url"),
    ] {
        let node: Value = json!({ "type": node_type, "title": "A", "body": "", "fields": fields });

        let message: String = error_text(&call(&client, "create_node", node).await);

        assert!(message.contains(expected), "{fields}: {message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn web_link_with_a_url_is_saved(pool: PgPool) {
    let client: Client = connect(pool).await;

    for url in ["http://a.example", "https://a.example/path?q=1#part"] {
        let link: Value =
            json!({ "type": "link", "title": "A", "body": "", "fields": { "url": url } });

        output(call(&client, "create_node", link).await);
    }
}
