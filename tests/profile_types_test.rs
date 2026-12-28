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

/// A profile type and what the tests save under it.
struct Profile {
    name: &'static str,
    /// Fields that use all the type takes.
    fields: Value,
    /// The field a node of the type cannot be saved without, if there is one.
    required: Option<&'static str>,
    /// A date field, given an impossible date to see it refused.
    date_field: &'static str,
}

/// Every profile type.
fn profiles() -> [Profile; 8] {
    [
        Profile {
            name: "work",
            fields: json!({ "organization": "Acme", "role": "Engineer", "location": "Oslo",
                            "start": "2020-03", "end": "2022-05-31" }),
            required: Some("organization"),
            date_field: "start",
        },
        Profile {
            name: "education",
            fields: json!({ "institution": "NTNU", "degree": "MSc", "field_of_study": "Physics",
                            "start": "2014", "end": "2019-06" }),
            required: Some("institution"),
            date_field: "end",
        },
        Profile {
            name: "project",
            fields: json!({ "role": "Author", "url": "https://a.example", "start": "2025",
                            "end": "2026" }),
            required: None,
            date_field: "start",
        },
        Profile {
            name: "certification",
            fields: json!({ "issuer": "ISC2", "issued": "2024-01-15", "expires": "2027-01",
                            "url": "https://a.example/c" }),
            required: Some("issuer"),
            date_field: "expires",
        },
        Profile {
            name: "volunteering",
            fields: json!({ "organization": "Red Cross", "role": "Driver", "start": "2021",
                            "end": "2023" }),
            required: Some("organization"),
            date_field: "end",
        },
        Profile {
            name: "achievement",
            fields: json!({ "date": "2024-02-29", "awarded_by": "City" }),
            required: None,
            date_field: "date",
        },
        Profile {
            name: "hobby",
            fields: json!({ "since": "2010" }),
            required: None,
            date_field: "since",
        },
        Profile {
            name: "personal_history",
            fields: json!({ "place": "Bergen", "date": "1999-05", "start": "1990",
                            "end": "2008" }),
            required: None,
            date_field: "date",
        },
    ]
}

/// The type with this name among those listed.
fn find_type<'types>(types: &'types [NodeType], name: &str) -> &'types NodeType {
    types
        .iter()
        .find(|node_type: &&NodeType| -> bool { node_type.name == name })
        .unwrap()
}

/// The node that saves these fields under this type.
fn node_of(node_type: &str, fields: &Value) -> Value {
    json!({ "type": node_type, "title": "A", "body": "", "fields": fields })
}

/// Asks to save a node of this type with these fields, and expects a refusal that says so.
async fn assert_refused(client: &Client, node_type: &str, fields: Value, expected: &str) {
    let node: Value = node_of(node_type, &fields);

    let message: String = error_text(&call(client, "create_node", node).await);

    assert!(message.contains(expected), "{node_type}: {message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn profile_type_accepts_all_its_fields(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let types: Vec<NodeType> = TypeService::new(pool).list().await.unwrap();

    for Profile { name, fields, .. } in profiles() {
        let seeded: &NodeType = find_type(&types, name);
        check_schema(seeded.field_schema.as_ref().unwrap()).unwrap();
        let node: Value = node_of(name, &fields);

        output(call(&client, "create_node", node).await);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn profile_type_refuses_bad_fields(pool: PgPool) {
    let client: Client = connect(pool).await;

    for Profile {
        name,
        fields: full,
        required,
        date_field,
    } in profiles()
    {
        if let Some(required) = required {
            let mut empty: Value = full.clone();
            empty[required] = json!("");
            assert_refused(&client, name, empty, required).await;
            let mut fields: Value = full.clone();
            fields.as_object_mut().unwrap().remove(required);
            assert_refused(&client, name, fields, required).await;
        }
        let mut impossible: Value = full.clone();
        impossible[date_field] = json!("2027-02-31");
        assert_refused(&client, name, impossible, date_field).await;
        let mut unknown: Value = full;
        unknown["colour"] = json!("red");
        assert_refused(&client, name, unknown, "colour").await;
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn one_time_event_is_saved_with_only_a_date(pool: PgPool) {
    let client: Client = connect(pool).await;
    let event: Value = json!({
        "type": "personal_history", "title": "A", "body": "", "fields": { "date": "1999-05-17" }
    });

    output(call(&client, "create_node", event).await);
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
    for Profile { name, .. } in profiles() {
        let kept: &NodeType = find_type(&types, name);
        assert_eq!(kept.description, "Mine", "{name}");
        let schema: &Value = kept.field_schema.as_ref().unwrap();
        assert_eq!(*schema == own_schema, name == "hobby", "{name}");
    }
}
