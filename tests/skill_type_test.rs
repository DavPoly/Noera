//! The built-in skill type, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::fields::field_validation::check_schema;
use noera::graph::node_types::type_model::NodeType;
use noera::graph::node_types::type_service::TypeService;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

/// The node that saves a skill with these fields.
fn skill_node(fields: &Value) -> Value {
    json!({ "type": "skill", "title": "Rust", "body": "", "fields": fields })
}

/// The `skill` type as it is stored.
async fn stored_skill_type(pool: &PgPool) -> NodeType {
    let types: Vec<NodeType> = TypeService::new(pool.clone()).list().await.unwrap();
    types
        .into_iter()
        .find(|node_type: &NodeType| -> bool { node_type.name == "skill" })
        .unwrap()
}

/// Runs the migration that adds the `skill` type once more.
async fn rerun_migration(pool: &PgPool) {
    sqlx::raw_sql(include_str!("../migrations/0010_skill_type.sql"))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_of_each_kind_is_saved(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    check_schema(
        stored_skill_type(&pool)
            .await
            .field_schema
            .as_ref()
            .unwrap(),
    )
    .unwrap();

    for fields in [
        json!({ "kind": "technical", "level": 1 }),
        json!({ "kind": "tool", "level": 5 }),
        json!({ "kind": "spoken_language", "level": 3 }),
        json!({ "kind": "soft" }),
    ] {
        output(call(&client, "create_node", skill_node(&fields)).await);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_refuses_bad_fields(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (fields, expected) in [
        (json!({}), "kind"),
        (json!({ "kind": "hard" }), "/kind"),
        (json!({ "kind": "tool", "level": 0 }), "/level"),
        (json!({ "kind": "tool", "level": 6 }), "/level"),
        (json!({ "kind": "tool", "level": 2.5 }), "/level"),
        (json!({ "kind": "tool", "colour": "red" }), "colour"),
    ] {
        let node: Value = skill_node(&fields);

        let message: String = error_text(&call(&client, "create_node", node).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_keeps_a_skill_type_of_the_user(pool: PgPool) {
    let own_schema: Value = json!({ "type": "object" });
    sqlx::query(
        "UPDATE node_types SET description = 'Mine', field_schema = $1 WHERE name = 'skill'",
    )
    .bind(&own_schema)
    .execute(&pool)
    .await
    .unwrap();

    rerun_migration(&pool).await;

    let kept: NodeType = stored_skill_type(&pool).await;
    assert_eq!(kept.description, "Mine");
    assert_eq!(kept.field_schema, Some(own_schema));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn migration_gives_a_schema_to_a_skill_type_without_one(pool: PgPool) {
    let seeded: Option<Value> = stored_skill_type(&pool).await.field_schema;
    sqlx::query(
        "UPDATE node_types SET description = 'Mine', field_schema = NULL WHERE name = 'skill'",
    )
    .execute(&pool)
    .await
    .unwrap();

    rerun_migration(&pool).await;

    let kept: NodeType = stored_skill_type(&pool).await;
    assert_eq!(kept.description, "Mine");
    assert_eq!(kept.field_schema, seeded);
}
