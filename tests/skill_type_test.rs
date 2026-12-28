//! The built-in skill type, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use noera::graph::fields::field_validation::check_schema;
use noera::graph::node_types::type_model::NodeType;
use noera::graph::node_types::type_service::TypeService;
use noera::graph::skills::skill_model::{SkillKind, SkillLevel};
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};
use support::node_types::{find_type, node_of};

/// The `skill` type as it is stored.
async fn stored_skill_type(pool: &PgPool) -> NodeType {
    let types: Vec<NodeType> = TypeService::new(pool.clone()).list().await.unwrap();
    find_type(&types, "skill").clone()
}

/// Runs the migrations that add the `skill` type and name its levels once more.
async fn rerun_migrations(pool: &PgPool) {
    for migration in [
        include_str!("../migrations/0010_skill_type.sql"),
        include_str!("../migrations/0013_skill_level_names.sql"),
    ] {
        sqlx::raw_sql(migration).execute(pool).await.unwrap();
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_of_each_kind_is_saved(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let skill_type: NodeType = stored_skill_type(&pool).await;
    check_schema(skill_type.field_schema.as_ref().unwrap()).unwrap();

    for fields in [
        json!({ "kind": "technical", "level": "beginner" }),
        json!({ "kind": "tool", "level": "expert" }),
        json!({ "kind": "spoken_language", "level": "intermediate" }),
        json!({ "kind": "soft" }),
    ] {
        output(call(&client, "create_node", node_of("skill", &fields)).await);
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_refuses_bad_fields(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (fields, expected) in [
        (json!({}), "kind"),
        (json!({ "kind": "hard" }), "/kind"),
        (json!({ "kind": "tool", "level": 3 }), "/level"),
        (json!({ "kind": "tool", "level": "master" }), "/level"),
        (json!({ "kind": "tool", "colour": "red" }), "colour"),
    ] {
        let node: Value = node_of("skill", &fields);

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
    let client: Client = connect(pool.clone()).await;
    let skill: Value = node_of("skill", &json!({ "level": 4 }));
    let id: Value = output(call(&client, "create_node", skill).await)["id"].clone();

    rerun_migrations(&pool).await;

    let kept: NodeType = stored_skill_type(&pool).await;
    assert_eq!(kept.description, "Mine");
    assert_eq!(kept.field_schema, Some(own_schema));
    let read: Value = output(call(&client, "get_node", json!({ "id": id })).await);
    assert_eq!(read["fields"], json!({ "level": 4 }));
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

    rerun_migrations(&pool).await;

    let kept: NodeType = stored_skill_type(&pool).await;
    assert_eq!(kept.description, "Mine");
    assert_eq!(kept.field_schema, seeded);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn skill_kinds_and_levels_are_those_of_the_built_in_schema(pool: PgPool) {
    let schema: Value = stored_skill_type(&pool).await.field_schema.unwrap();

    assert_eq!(schema["properties"]["kind"]["enum"], json!(SkillKind::ALL));
    assert_eq!(
        schema["properties"]["level"]["enum"],
        json!(SkillLevel::ALL)
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn numeric_levels_become_names_in_nodes_and_their_history(pool: PgPool) {
    // Back to the schema with numbers, which only the first migration writes.
    sqlx::query("UPDATE node_types SET field_schema = NULL WHERE name = 'skill'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0010_skill_type.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let client: Client = connect(pool.clone()).await;
    let skill: Value = node_of("skill", &json!({ "kind": "tool", "level": 4 }));
    let id: Value = output(call(&client, "create_node", skill).await)["id"].clone();
    let edit: Value = json!({ "id": id, "expected_revision": 1,
        "fields": { "kind": "tool", "level": 2 } });
    output(call(&client, "update_node", edit).await);

    rerun_migrations(&pool).await;

    let read: Value = output(call(&client, "get_node", json!({ "id": id })).await);
    assert_eq!(read["fields"], json!({ "kind": "tool", "level": "basic" }));
    let revert: Value = json!({ "id": id, "expected_revision": 2, "revision": 1 });
    output(call(&client, "revert_node", revert).await);
    let read: Value = output(call(&client, "get_node", json!({ "id": id })).await);
    assert_eq!(read["fields"]["level"], "advanced");
}
