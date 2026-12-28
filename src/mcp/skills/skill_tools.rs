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
    ListSkillsInput, RestoredSkillLink, SkillLink, SkillLinkKey, UpdatedSkillLink,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{LinkDetails, LinkKey, SkillList, SkillRelation};
use crate::mcp::mcp_tool_server::{McpToolServer, parse_end, parse_id, report};

/// Reports an input of this tool that broke a rule.
fn invalid(tool: &'static str) -> impl Fn(ValidationError) -> String {
    move |error: ValidationError| -> String { report(tool, &error.into()) }
}

/// The checked key of a call, and its two ids in their standard form.
fn parse_key(
    tool: &'static str,
    skill_id: &str,
    node_id: &str,
    relation: SkillRelation,
) -> Result<(LinkKey, String, String), String> {
    let skill: Uuid = parse_end(tool, "skill_id", skill_id)?;
    let node: Uuid = parse_end(tool, "node_id", node_id)?;
    let key: LinkKey = LinkKey::new(skill, node, relation).map_err(invalid(tool))?;
    Ok((key, skill.to_string(), node.to_string()))
}

/// The checked key of a call that names only the link, and how it is answered.
fn parse_link_key(
    tool: &'static str,
    input: &SkillLinkKey,
) -> Result<(LinkKey, SkillLinkKey), String> {
    let (key, skill_id, node_id): (LinkKey, String, String) =
        parse_key(tool, &input.skill_id, &input.node_id, input.relation)?;
    let answer: SkillLinkKey = SkillLinkKey {
        skill_id,
        node_id,
        relation: input.relation,
    };
    Ok((key, answer))
}

/// The checked key and details of a call, and how it is answered: with the ids in their
/// standard form and the proof as saved.
fn parse_link(
    tool: &'static str,
    link: SkillLink,
) -> Result<(LinkKey, LinkDetails, SkillLink), String> {
    let (key, skill_id, node_id): (LinkKey, String, String) =
        parse_key(tool, &link.skill_id, &link.node_id, link.relation)?;
    let details: LinkDetails =
        LinkDetails::new(link.start.clone(), link.end.clone(), link.proof.as_deref())
            .map_err(invalid(tool))?;
    let answer: SkillLink = SkillLink {
        skill_id,
        node_id,
        proof: details.proof().map(str::to_owned),
        ..link
    };
    Ok((key, details, answer))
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

    #[tool(
        description = UNLINK_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn unlink_skill(
        &self,
        Parameters(input): Parameters<SkillLinkKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillLinkKey>, String> {
        let (key, link): (LinkKey, SkillLinkKey) = parse_link_key("unlink_skill", &input)?;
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
    ) -> Result<Json<RestoredSkillLink>, String> {
        let (key, link): (LinkKey, SkillLinkKey) = parse_link_key("restore_skill_link", &input)?;
        let details: LinkDetails = self
            .skill_service
            .restore(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("restore_skill_link", &error) })?;
        tracing::info!(skill_id = %link.skill_id, node_id = %link.node_id, "skill link restored");
        Ok(Json(RestoredSkillLink { link, details }))
    }
}
