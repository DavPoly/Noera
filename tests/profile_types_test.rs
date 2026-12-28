//! The built-in profile types, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::fields::field_validation::check_schema;
use noera::graph::node_types::type_model::NodeType;
use noera::graph::node_types::type_service::TypeService;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

/// Each profile type with fields that use all it takes, its required field and a date field.
fn profiles() -> [(&'static str, Value, Option<&'static str>, &'static str); 8] {
    [
        (
            "work",
            json!({ "organization": "Acme", "role": "Engineer", "location": "Oslo",
                    "start": "2020-03", "end": "2022-05-31" }),
            Some("organization"),
            "start",
        ),
        (
            "education",
            json!({ "institution": "NTNU", "degree": "MSc", "field_of_study": "Physics",
                    "start": "2014", "end": "2019-06" }),
            Some("institution"),
            "end",
        ),
        (
            "project",
            json!({ "role": "Author", "url": "https://a.example", "start": "2025",
                    "end": "2026" }),
            None,
            "start",
        ),
        (
            "certification",
            json!({ "issuer": "ISC2", "issued": "2024-01-15", "expires": "2027-01",
                    "url": "https://a.example/c" }),
            Some("issuer"),
            "expires",
        ),
        (
            "volunteering",
            json!({ "organization": "Red Cross", "role": "Driver", "start": "2021",
                    "end": "2023" }),
            Some("organization"),
            "end",
        ),
        (
            "achievement",
            json!({ "date": "2024-02-29", "awarded_by": "City" }),
            None,
            "date",
        ),
        ("hobby", json!({ "since": "2010" }), None, "since"),
        (
            "personal_history",
            json!({ "place": "Bergen", "start": "1990", "end": "2008" }),
            None,
            "start",
        ),
    ]
}

/// Asks to save a node of this type with these fields, and expects a refusal that says so.
async fn assert_refused(client: &Client, node_type: &str, fields: Value, expected: &str) {
    let node: Value = json!({ "type": node_type, "title": "A", "body": "", "fields": fields });

    let message: String = error_text(&call(client, "create_node", node).await);

    assert!(message.contains(expected), "{node_type}: {message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn profile_type_accepts_all_its_fields(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let types: Vec<NodeType> = TypeService::new(pool).list().await.unwrap();

    for (name, fields, _, _) in profiles() {
        let seeded: &NodeType = types
            .iter()
            .find(|node_type: &&NodeType| -> bool { node_type.name == name })
            .unwrap();
        check_schema(seeded.field_schema.as_ref().unwrap()).unwrap();
        let node: Value = json!({ "type": name, "title": "A", "body": "", "fields": fields });

        output(call(&client, "create_node", node).await);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn profile_type_refuses_bad_fields(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (name, full, required, date) in profiles() {
        if let Some(required) = required {
            let mut fields: Value = full.clone();
            fields.as_object_mut().unwrap().remove(required);
            assert_refused(&client, name, fields, required).await;
        }
        let mut impossible: Value = full.clone();
        impossible[date] = json!("2027-02-31");
        assert_refused(&client, name, impossible, date).await;
        let mut unknown: Value = full;
        unknown["colour"] = json!("red");
        assert_refused(&client, name, unknown, "colour").await;
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn profile_link_must_be_a_web_url(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (name, fields) in [
        ("project", json!({ "url": "https://a.example:bogus" })),
        (
            "certification",
            json!({ "issuer": "A", "url": "https://a.example:bogus" }),
        ),
    ] {
        assert_refused(&client, name, fields, "/url").await;
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_keeps_a_type_of_the_user(pool: PgPool) {
    let own_schema: Value = json!({ "type": "object" });
    // The types as a user may have defined them before the migration.
    sqlx::query("UPDATE node_types SET description = 'Mine', field_schema = NULL")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE node_types SET field_schema = $1 WHERE name = 'hobby'")
        .bind(&own_schema)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!("../migrations/0009_profile_types.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let types: Vec<NodeType> = TypeService::new(pool).list().await.unwrap();
    for (name, _, _, _) in profiles() {
        let kept: &NodeType = types
            .iter()
            .find(|node_type: &&NodeType| -> bool { node_type.name == name })
            .unwrap();
        assert_eq!(kept.description, "Mine", "{name}");
        let schema: &Value = kept.field_schema.as_ref().unwrap();
        assert_eq!(*schema == own_schema, name == "hobby", "{name}");
    }
}
