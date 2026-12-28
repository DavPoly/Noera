//! Inputs and outputs of the skill tools.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::graph::skills::skill_constants::MAX_PROOF_CHARS;
use crate::graph::skills::skill_model::{LinkDetails, SkillRelation};

/// Input of `list_skills`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListSkillsInput {
    /// Only this skill, a UUID.
    pub skill_id: Option<String>,
    /// How many skills to skip.
    #[serde(default)]
    pub offset: u32,
}

/// Input of `link_skill` and `update_skill_link`, and output of the first.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillLink {
    /// The skill, a UUID.
    pub skill_id: String,
    /// The node it relates to, a UUID.
    pub node_id: String,
    /// How it relates.
    pub relation: SkillRelation,
    /// When it began.
    pub start: Option<String>,
    /// When it ended.
    pub end: Option<String>,
    /// What shows it. Must not be blank.
    #[schemars(length(min = 1, max = MAX_PROOF_CHARS))]
    pub proof: Option<String>,
}

/// Input of `unlink_skill` and `restore_skill_link`, and output of the first.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillLinkKey {
    /// The skill, a UUID.
    pub skill_id: String,
    /// The node it relates to, a UUID.
    pub node_id: String,
    /// How it relates.
    pub relation: SkillRelation,
}

/// Output of `restore_skill_link`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RestoredSkillLink {
    /// The link that is back.
    #[serde(flatten)]
    pub link: SkillLinkKey,
    /// The details it has.
    #[serde(flatten)]
    pub details: LinkDetails,
}

/// Output of `update_skill_link`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct UpdatedSkillLink {
    /// The link as it is now.
    #[serde(flatten)]
    pub link: SkillLink,
    /// The details it had before.
    pub replaced: LinkDetails,
}
