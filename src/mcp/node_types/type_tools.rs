//! The tools that define and list node types.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use serde_json::Value;
use tokio::task::JoinError;
use tokio_util::sync::CancellationToken;

use super::type_constants::{DEFINE_TYPE_DESCRIPTION, LIST_TYPES_AND_RELATIONS_DESCRIPTION};
use super::type_model::{
    DefineTypeInput, ListTypesAndRelationsInput, ListTypesAndRelationsOutput, TypeOutput,
};
use crate::common::errors::Error;
use crate::graph::fields::field_constants::UNCHECKED_REASON;
use crate::graph::node_types::type_model::{NewNodeType, NodeType};
use crate::mcp::mcp_tool_server::{McpToolServer, report};

/// Builds the type to define from the tool input, compiling its field schema if given.
fn build_type(input: DefineTypeInput) -> Result<NewNodeType, Error> {
    let new_type: NewNodeType = NewNodeType::new(&input.name, &input.description)?;
    match input.fields {
        Some(schema) => new_type.with_field_schema(Value::Object(schema)),
        None => Ok(new_type),
    }
}

#[tool_router(router = type_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = DEFINE_TYPE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn define_type(
        &self,
        Parameters(input): Parameters<DefineTypeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<TypeOutput>, String> {
        // Compiling a schema takes processor time, so it runs off the async workers.
        let new_type: NewNodeType =
            tokio::task::spawn_blocking(move || -> Result<NewNodeType, Error> {
                build_type(input)
            })
            .await
            .unwrap_or_else(|_: JoinError| -> Result<NewNodeType, Error> {
                Err(Error::InvalidSchema {
                    reason: UNCHECKED_REASON.to_owned(),
                })
            })
            .map_err(|error: Error| -> String { report("define_type", &error) })?;
        let defined: NodeType = self
            .type_service
            .define(new_type, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("define_type", &error) })?;
        tracing::info!("node type defined");
        Ok(Json(defined.into()))
    }

    #[tool(
        description = LIST_TYPES_AND_RELATIONS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_types_and_relations(
        &self,
        Parameters(ListTypesAndRelationsInput {}): Parameters<ListTypesAndRelationsInput>,
    ) -> Result<Json<ListTypesAndRelationsOutput>, String> {
        let report_failure =
            |error: Error| -> String { report("list_types_and_relations", &error) };
        let types: Vec<NodeType> = self.type_service.list().await.map_err(report_failure)?;
        let relations: Vec<String> = self
            .edge_service
            .relations()
            .await
            .map_err(report_failure)?;
        Ok(Json(ListTypesAndRelationsOutput {
            types: types.into_iter().map(Into::into).collect(),
            relations,
        }))
    }
}
