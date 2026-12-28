//! The tools that list skills, and link, unlink, restore and change their links.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::skill_constants::{
    LINK_SKILL_DESCRIPTION, LIST_SKILLS_DESCRIPTION, RESTORE_SKILL_LINK_DESCRIPTION,
    UNLINK_SKILL_DESCRIPTION, UPDATE_SKILL_LINK_DESCRIPTION,
};
use super::skill_model::{
    ListSkillsInput, SavedSkillLink, SkillLink, SkillLinkKey, UpdatedSkillLink,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{LinkDetails, LinkKey, SkillList};
use crate::mcp::mcp_tool_server::{McpToolServer, parse_end, parse_id, report};

/// Reports an input of this tool that broke a rule.
fn invalid(tool: &'static str) -> impl Fn(ValidationError) -> String {
    move |error: ValidationError| -> String { report(tool, &error.into()) }
}

/// The checked key of a call, and how it is answered: with the ids in their standard form.
fn parse_key(tool: &'static str, input: &SkillLinkKey) -> Result<(LinkKey, SkillLinkKey), String> {
    let skill: Uuid = parse_end(tool, "skill_id", &input.skill_id)?;
    let node: Uuid = parse_end(tool, "node_id", &input.node_id)?;
    let key: LinkKey = LinkKey::new(skill, node, input.relation).map_err(invalid(tool))?;
    let answer: SkillLinkKey = SkillLinkKey {
        skill_id: skill.to_string(),
        node_id: node.to_string(),
        relation: input.relation,
    };
    Ok((key, answer))
}

/// The checked key of a call that saves a link, and the link as it will be saved.
fn parse_link(tool: &'static str, input: SkillLink) -> Result<(LinkKey, SavedSkillLink), String> {
    let (key, link): (LinkKey, SkillLinkKey) = parse_key(tool, &input.key)?;
    let details: LinkDetails =
        LinkDetails::new(input.start, input.end, input.proof.as_deref()).map_err(invalid(tool))?;
    Ok((key, SavedSkillLink { link, details }))
}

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

    #[tool(
        description = LINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn link_skill(
        &self,
        Parameters(input): Parameters<SkillLink>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedSkillLink>, String> {
        let (key, saved): (LinkKey, SavedSkillLink) = parse_link("link_skill", input)?;
        self.skill_service
            .link(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("link_skill", &error) })?;
        let link: &SkillLinkKey = &saved.link;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill linked");
        Ok(Json(saved))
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
        let (key, saved): (LinkKey, SavedSkillLink) = parse_link("update_skill_link", input)?;
        let replaced: LinkDetails = self
            .skill_service
            .update(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("update_skill_link", &error) })?;
        let link: &SkillLinkKey = &saved.link;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill link updated");
        Ok(Json(UpdatedSkillLink { saved, replaced }))
    }

    #[tool(
        description = UNLINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn unlink_skill(
        &self,
        Parameters(input): Parameters<SkillLinkKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillLinkKey>, String> {
        let (key, link): (LinkKey, SkillLinkKey) = parse_key("unlink_skill", &input)?;
        self.skill_service
            .unlink(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("unlink_skill", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill unlinked");
        Ok(Json(link))
    }

    #[tool(
        description = RESTORE_SKILL_LINK_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn restore_skill_link(
        &self,
        Parameters(input): Parameters<SkillLinkKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedSkillLink>, String> {
        let (key, link): (LinkKey, SkillLinkKey) = parse_key("restore_skill_link", &input)?;
        let details: LinkDetails = self
            .skill_service
            .restore(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("restore_skill_link", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill link restored");
        Ok(Json(SavedSkillLink { link, details }))
    }
}
