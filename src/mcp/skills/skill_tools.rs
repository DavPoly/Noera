//! The tools that list skills, and map, unmap, restore and change their mappings.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::skill_constants::{
    LIST_SKILLS_DESCRIPTION, MAP_SKILL_DESCRIPTION, RESTORE_SKILL_MAPPING_DESCRIPTION,
    UNMAP_SKILL_DESCRIPTION, UPDATE_SKILL_MAPPING_DESCRIPTION,
};
use super::skill_model::{
    ListSkillsInput, SavedSkillMapping, SkillMapping, SkillMappingKey, UpdatedSkillMapping,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::skills::skill_model::{MappingDetails, MappingKey, SkillList};
use crate::mcp::mcp_tool_server::{McpToolServer, parse_end, parse_id, report};

/// Reports an input of this tool that broke a rule.
fn invalid(tool: &'static str) -> impl Fn(ValidationError) -> String {
    move |error: ValidationError| -> String { report(tool, &error.into()) }
}

/// The checked key of a call, and how it is answered: with the ids in their standard form.
fn parse_key(
    tool: &'static str,
    input: &SkillMappingKey,
) -> Result<(MappingKey, SkillMappingKey), String> {
    let skill: Uuid = parse_end(tool, "skill_id", &input.skill_id)?;
    let node: Uuid = parse_end(tool, "node_id", &input.node_id)?;
    let key: MappingKey = MappingKey::new(skill, node, input.relation).map_err(invalid(tool))?;
    let answer: SkillMappingKey = SkillMappingKey {
        skill_id: skill.to_string(),
        node_id: node.to_string(),
        relation: input.relation,
    };
    Ok((key, answer))
}

/// The checked key of a call that saves a mapping, and the mapping as it will be saved.
fn parse_mapping(
    tool: &'static str,
    input: SkillMapping,
) -> Result<(MappingKey, SavedSkillMapping), String> {
    let (key, mapping): (MappingKey, SkillMappingKey) = parse_key(tool, &input.key)?;
    let details: MappingDetails =
        MappingDetails::new(input.start, input.end, input.proof.as_deref())
            .map_err(invalid(tool))?;
    Ok((key, SavedSkillMapping { mapping, details }))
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
        description = MAP_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn map_skill(
        &self,
        Parameters(input): Parameters<SkillMapping>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedSkillMapping>, String> {
        let (key, saved): (MappingKey, SavedSkillMapping) = parse_mapping("map_skill", input)?;
        self.skill_service
            .map_skill(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("map_skill", &error) })?;
        let mapping: &SkillMappingKey = &saved.mapping;
        tracing::info!(skill_id = %mapping.skill_id, node_id = %mapping.node_id, "skill mapped");
        Ok(Json(saved))
    }

    #[tool(
        description = UPDATE_SKILL_MAPPING_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn update_skill_mapping(
        &self,
        Parameters(input): Parameters<SkillMapping>,
        cancellation: CancellationToken,
    ) -> Result<Json<UpdatedSkillMapping>, String> {
        let (key, saved): (MappingKey, SavedSkillMapping) =
            parse_mapping("update_skill_mapping", input)?;
        let replaced: MappingDetails = self
            .skill_service
            .update(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("update_skill_mapping", &error) })?;
        let mapping: &SkillMappingKey = &saved.mapping;
        tracing::info!(
            skill_id = %mapping.skill_id,
            node_id = %mapping.node_id,
            "skill mapping updated"
        );
        Ok(Json(UpdatedSkillMapping { saved, replaced }))
    }

    #[tool(
        description = UNMAP_SKILL_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn unmap_skill(
        &self,
        Parameters(input): Parameters<SkillMappingKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SkillMappingKey>, String> {
        let (key, mapping): (MappingKey, SkillMappingKey) = parse_key("unmap_skill", &input)?;
        self.skill_service
            .unmap(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("unmap_skill", &error) })?;
        tracing::info!(skill_id = %mapping.skill_id, node_id = %mapping.node_id, "skill unmapped");
        Ok(Json(mapping))
    }

    #[tool(
        description = RESTORE_SKILL_MAPPING_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn restore_skill_mapping(
        &self,
        Parameters(input): Parameters<SkillMappingKey>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedSkillMapping>, String> {
        let (key, mapping): (MappingKey, SkillMappingKey) =
            parse_key("restore_skill_mapping", &input)?;
        let details: MappingDetails = self
            .skill_service
            .restore(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("restore_skill_mapping", &error) })?;
        tracing::info!(
            skill_id = %mapping.skill_id,
            node_id = %mapping.node_id,
            "skill mapping restored"
        );
        Ok(Json(SavedSkillMapping { mapping, details }))
    }
}
