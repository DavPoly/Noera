//! Input of the skill tool.

use schemars::JsonSchema;
use serde::Deserialize;

/// Input of `list_skills`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListSkillsInput {
    /// Only this skill, a UUID.
    pub skill_id: Option<String>,
    /// How many skills to skip; ignored with `skill_id`.
    #[serde(default)]
    pub offset: u32,
}
