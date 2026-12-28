//! The tools that link skills and change the links.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::skill_constants::{LINK_SKILL_DESCRIPTION, UPDATE_SKILL_LINK_DESCRIPTION};
use super::skill_model::{SkillLink, UpdatedSkillLink};
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{LinkDetails, LinkKey};
use crate::mcp::mcp_tool_server::{McpToolServer, parse_end, report};

/// The checked key and details of a call, and how it is answered: with the ids in their
/// standard form and the proof as saved.
fn parse_link(
    tool: &'static str,
    mut link: SkillLink,
) -> Result<(LinkKey, LinkDetails, SkillLink), String> {
    let skill: Uuid = parse_end(tool, "skill_id", &link.skill_id)?;
    let node: Uuid = parse_end(tool, "node_id", &link.node_id)?;
    let refuse = |error: ValidationError| -> String { report(tool, &error.into()) };
    let key: LinkKey = LinkKey::new(skill, node, link.relation).map_err(refuse)?;
    let details: LinkDetails =
        LinkDetails::new(link.start.clone(), link.end.clone(), link.proof.as_deref())
            .map_err(refuse)?;
    (link.skill_id, link.node_id) = (skill.to_string(), node.to_string());
    link.proof = details.proof().map(str::to_owned);
    Ok((key, details, link))
}

#[tool_router(router = skill_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = LINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn link_skill(
        &self,
        Parameters(input): Parameters<SkillLink>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillLink>, String> {
        let (key, details, link): (LinkKey, LinkDetails, SkillLink) =
            parse_link("link_skill", input)?;
        self.skill_service
            .link(key, &details, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("link_skill", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill linked");
        Ok(Json(link))
    }

    #[tool(
        description = UPDATE_SKILL_LINK_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn update_skill_link(
        &self,
        Parameters(input): Parameters<SkillLink>,
        cancellation: CancellationToken,
    ) -> Result<Json<UpdatedSkillLink>, String> {
        let (key, details, link): (LinkKey, LinkDetails, SkillLink) =
            parse_link("update_skill_link", input)?;
        let replaced: LinkDetails = self
            .skill_service
            .update(key, &details, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("update_skill_link", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill link updated");
        Ok(Json(UpdatedSkillLink { link, replaced }))
    }
}
