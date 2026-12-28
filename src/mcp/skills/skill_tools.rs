//! The tools that link and unlink skills.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::skill_constants::{LINK_SKILL_DESCRIPTION, UNLINK_SKILL_DESCRIPTION};
use super::skill_model::{SkillLink, SkillLinkKey};
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{LinkDetails, LinkKey, SkillRelation};
use crate::mcp::edges::edge_tools::parse_end;
use crate::mcp::mcp_tool_server::{McpToolServer, report};

/// The checked key of a call. The ids are rewritten in their standard form.
fn parse_key(
    tool: &'static str,
    skill_id: &mut String,
    node_id: &mut String,
    relation: SkillRelation,
) -> Result<LinkKey, String> {
    let skill: Uuid = parse_end(tool, "skill_id", skill_id)?;
    let node: Uuid = parse_end(tool, "node_id", node_id)?;
    (*skill_id, *node_id) = (skill.to_string(), node.to_string());
    LinkKey::new(skill, node, relation)
        .map_err(|error: ValidationError| -> String { report(tool, &error.into()) })
}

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
        let key: LinkKey = parse_key(
            "link_skill",
            &mut link.skill_id,
            &mut link.node_id,
            link.relation,
        )?;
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

    #[tool(
        description = UNLINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn unlink_skill(
        &self,
        Parameters(mut link): Parameters<SkillLinkKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillLinkKey>, String> {
        let key: LinkKey = parse_key(
            "unlink_skill",
            &mut link.skill_id,
            &mut link.node_id,
            link.relation,
        )?;
        self.skill_service
            .unlink(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("unlink_skill", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill unlinked");
        Ok(Json(link))
    }
}
