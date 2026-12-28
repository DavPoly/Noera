//! The tool that links skills.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::skill_constants::LINK_SKILL_DESCRIPTION;
use super::skill_model::SkillLink;
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{LinkDetails, LinkKey};
use crate::mcp::edges::edge_tools::parse_end;
use crate::mcp::mcp_tool_server::{McpToolServer, report};

#[tool_router(router = skill_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = LINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn link_skill(
        &self,
        Parameters(mut link): Parameters<SkillLink>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillLink>, String> {
        let skill: Uuid = parse_end("link_skill", "skill_id", &link.skill_id)?;
        let node: Uuid = parse_end("link_skill", "node_id", &link.node_id)?;
        (link.skill_id, link.node_id) = (skill.to_string(), node.to_string());
        let key: LinkKey = LinkKey::new(skill, node, link.relation)
            .map_err(|error: ValidationError| -> String { report("link_skill", &error.into()) })?;
        let details: LinkDetails =
            LinkDetails::new(link.start.clone(), link.end.clone(), link.proof.as_deref()).map_err(
                |error: ValidationError| -> String { report("link_skill", &error.into()) },
            )?;
        self.skill_service
            .link(key, &details, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("link_skill", &error) })?;
        link.proof = details.proof().map(str::to_owned);
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill linked");
        Ok(Json(link))
    }
}
