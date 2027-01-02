//! The tool that lists skills.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use uuid::Uuid;

use super::skill_constants::LIST_SKILLS_DESCRIPTION;
use super::skill_model::ListSkillsInput;
use crate::common::errors::Error;
use crate::graph::skills::skill_model::SkillList;
use crate::mcp::mcp_tool_server::{McpToolServer, parse_id, report};

#[tool_router(router = skill_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = LIST_SKILLS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_skills(
        &self,
        Parameters(input): Parameters<ListSkillsInput>,
    ) -> Result<Json<SkillList>, String> {
        let only: Option<Uuid> = input
            .skill_id
            .map(|id: String| -> Result<Uuid, String> { parse_id("list_skills", &id) })
            .transpose()?;
        let list: SkillList = self
            .skill_service
            .list(only, input.offset)
            .await
            .map_err(|error: Error| -> String { report("list_skills", &error) })?;
        Ok(Json(list))
    }
}
