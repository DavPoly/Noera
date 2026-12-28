//! The tool that lists to-dos.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::todo_constants::LIST_TODOS_DESCRIPTION;
use super::todo_model::{ListTodosInput, ListTodosOutput};
use crate::common::errors::Error;
use crate::graph::todos::todo_model::TodoList;
use crate::mcp::mcp_tool_server::{McpToolServer, report};

#[tool_router(router = todo_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = LIST_TODOS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_todos(
        &self,
        Parameters(input): Parameters<ListTodosInput>,
    ) -> Result<Json<ListTodosOutput>, String> {
        let list: TodoList = self
            .todo_service
            .list(input.status)
            .await
            .map_err(|error: Error| -> String { report("list_todos", &error) })?;
        Ok(Json(list.into()))
    }
}
