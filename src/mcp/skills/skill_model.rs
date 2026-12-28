//! Inputs of the skill tools, which are also their outputs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::graph::skills::skill_constants::MAX_PROOF_CHARS;
use crate::graph::skills::skill_model::SkillRelation;

/// Input and output of `link_skill`.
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

/// Input and output of `unlink_skill`.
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
