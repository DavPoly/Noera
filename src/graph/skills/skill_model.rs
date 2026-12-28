//! Shapes of skill links and the validation of new ones.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::skill_constants::MAX_PROOF_CHARS;
use crate::common::errors::ValidationError;
use crate::common::validation::check_trimmed;
use crate::graph::fields::field_formats::is_partial_date;

/// How a skill relates to a node.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum SkillRelation {
    /// The skill was applied there.
    Used,
    /// The skill was acquired there.
    Learned,
    /// The skill was passed on there.
    Taught,
}

/// What tells one link from another.
#[derive(Debug, Clone, Copy)]
pub struct LinkKey {
    pub(super) skill_id: Uuid,
    pub(super) node_id: Uuid,
    pub(super) relation: SkillRelation,
}

impl LinkKey {
    /// Checks that the skill and the node differ.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::SelfConnection`] when both are the same node.
    pub fn new(
        skill_id: Uuid,
        node_id: Uuid,
        relation: SkillRelation,
    ) -> Result<Self, ValidationError> {
        if skill_id == node_id {
            return Err(ValidationError::SelfConnection);
        }
        Ok(Self {
            skill_id,
            node_id,
            relation,
        })
    }

    /// The skill and the node, each named by its input.
    pub(super) fn ends(&self) -> [(&'static str, Uuid); 2] {
        [("skill_id", self.skill_id), ("node_id", self.node_id)]
    }
}

/// When a link held and what shows it, checked.
#[derive(Debug, Clone, Serialize, JsonSchema, sqlx::FromRow)]
pub struct LinkDetails {
    /// When it began.
    #[sqlx(rename = "start_date")]
    pub(super) start: Option<String>,
    /// When it ended.
    #[sqlx(rename = "end_date")]
    pub(super) end: Option<String>,
    /// What shows it.
    pub(super) proof: Option<String>,
}

impl LinkDetails {
    /// Checks the dates, and trims and checks the proof. The end may precede the start.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when a date is not a partial date that exists, or the
    /// trimmed proof is blank, longer than [`MAX_PROOF_CHARS`] or holds a NUL character.
    pub fn new(
        start: Option<String>,
        end: Option<String>,
        proof: Option<&str>,
    ) -> Result<Self, ValidationError> {
        for (field, date) in [("start", &start), ("end", &end)] {
            if date
                .as_deref()
                .is_some_and(|date: &str| -> bool { !is_partial_date(date) })
            {
                return Err(ValidationError::InvalidDate { field });
            }
        }
        let proof: Option<String> = proof
            .map(|text: &str| -> Result<String, ValidationError> {
                check_trimmed("proof", text, MAX_PROOF_CHARS)
            })
            .transpose()?;
        Ok(Self { start, end, proof })
    }

    /// The proof as it is saved.
    #[must_use]
    pub fn proof(&self) -> Option<&str> {
        self.proof.as_deref()
    }
}

/// A link as listed under its skill.
#[derive(Debug, Serialize, JsonSchema, sqlx::FromRow)]
pub struct SkillNote {
    #[serde(skip)]
    pub(super) skill_id: String,
    /// The node the skill relates to.
    pub node_id: String,
    /// Kind of that node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of that node.
    pub title: String,
    /// How the skill relates to it.
    pub relation: SkillRelation,
    /// When it held and what shows it.
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub details: LinkDetails,
    /// How many links the skill has, including those left out.
    #[serde(skip)]
    pub(super) total_links: i64,
}

/// A skill and its links.
#[derive(Debug, Serialize, JsonSchema, sqlx::FromRow)]
pub struct ListedSkill {
    /// Identifier of the node.
    pub id: String,
    /// Name of the skill.
    pub name: String,
    /// What sort of skill it is.
    pub kind: Option<String>,
    /// From 1, a beginner, to 5, an expert.
    pub level: Option<Value>,
    /// Links to live nodes, the latest first, up to the cap.
    #[sqlx(skip)]
    pub links: Vec<SkillNote>,
    /// How many links there are, including those left out.
    #[sqlx(skip)]
    pub total_links: i64,
}

/// One page of skills.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SkillList {
    /// The skills, by name.
    pub skills: Vec<ListedSkill>,
    /// How many skills match, including those on other pages.
    pub total: i64,
}
