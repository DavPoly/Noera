//! Shapes of skill mappings and the validation of new ones.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::skill_constants::MAX_PROOF_CHARS;
use crate::common::errors::ValidationError;
use crate::common::validation::check_trimmed;
use crate::graph::fields::field_formats::check_period;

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

impl SkillRelation {
    /// Every relation.
    pub const ALL: [Self; 3] = [Self::Used, Self::Learned, Self::Taught];

    /// The name of the connection that says this.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Used => "used",
            Self::Learned => "learned",
            Self::Taught => "taught",
        }
    }
}

/// What tells one mapping from another.
#[derive(Debug, Clone, Copy)]
pub struct MappingKey {
    pub(super) skill_id: Uuid,
    pub(super) node_id: Uuid,
    pub(super) relation: SkillRelation,
}

impl MappingKey {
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

/// When a mapping held and what shows it, checked.
#[derive(Debug, Clone, Serialize, JsonSchema, sqlx::FromRow)]
pub struct MappingDetails {
    /// When it began.
    #[sqlx(rename = "start_date")]
    pub(super) start: Option<String>,
    /// When it ended.
    #[sqlx(rename = "end_date")]
    pub(super) end: Option<String>,
    /// What shows it.
    pub(super) proof: Option<String>,
}

impl MappingDetails {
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
        check_period(start.as_deref(), end.as_deref())?;
        let proof: Option<String> = proof
            .map(|text: &str| -> Result<String, ValidationError> {
                check_trimmed("proof", text, MAX_PROOF_CHARS)
            })
            .transpose()?;
        Ok(Self { start, end, proof })
    }
}

/// The sorts of skill that the built-in `skill` type allows.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum SkillKind {
    /// Know-how of a field.
    Technical,
    /// Use of a tool.
    Tool,
    /// A language one speaks.
    SpokenLanguage,
    /// A way of working with people.
    Soft,
}

impl SkillKind {
    /// Every kind.
    pub const ALL: [Self; 4] = [
        Self::Technical,
        Self::Tool,
        Self::SpokenLanguage,
        Self::Soft,
    ];

    /// The kind as the `fields` of a skill store it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Technical => "technical",
            Self::Tool => "tool",
            Self::SpokenLanguage => "spoken_language",
            Self::Soft => "soft",
        }
    }
}

/// How good the user is at a skill, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum SkillLevel {
    /// Needs help.
    Beginner,
    /// Manages simple tasks.
    Basic,
    /// Works without help on usual tasks.
    Intermediate,
    /// Handles hard tasks.
    Advanced,
    /// Others turn to them.
    Expert,
}

impl SkillLevel {
    /// Every level, lowest first.
    pub const ALL: [Self; 5] = [
        Self::Beginner,
        Self::Basic,
        Self::Intermediate,
        Self::Advanced,
        Self::Expert,
    ];

    /// The level as the `fields` of a skill store it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Beginner => "beginner",
            Self::Basic => "basic",
            Self::Intermediate => "intermediate",
            Self::Advanced => "advanced",
            Self::Expert => "expert",
        }
    }
}

/// A mapping as listed under its skill.
#[derive(Debug, Serialize, JsonSchema, sqlx::FromRow)]
pub struct ListedMapping {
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
    pub details: MappingDetails,
}

/// A skill and its mappings.
#[derive(Debug, Serialize, JsonSchema, sqlx::FromRow)]
pub struct ListedSkill {
    /// Identifier of the node.
    pub id: String,
    /// Name of the skill.
    pub name: String,
    /// What sort of skill it is; null when none of these is stored.
    pub kind: Option<SkillKind>,
    /// How good the user is at it; null when none of these is stored.
    pub level: Option<SkillLevel>,
    /// Mappings to live nodes, the latest first, up to the cap.
    #[sqlx(skip)]
    pub mappings: Vec<ListedMapping>,
    /// How many mappings there are, including those left out.
    #[sqlx(skip)]
    pub total_mappings: i64,
}

/// One page of skills.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SkillList {
    /// The skills, by name.
    pub skills: Vec<ListedSkill>,
    /// How many skills match, including those on other pages.
    pub total: i64,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// Checks that `ALL` holds every variant, and `as_str` its serde name.
    fn assert_names<Type: JsonSchema + Serialize>(all: &[Type], stored: &[&str]) {
        // The schema lists every name of the type, so a variant missing from `ALL` shows.
        let schema: Value = json!(schemars::schema_for!(Type));
        let names: Vec<&str> = schema["oneOf"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|variant: &Value| -> Option<&str> { variant["const"].as_str() })
            .collect();

        assert_eq!(names, stored, "{schema}");
        assert_eq!(json!(names), json!(all));
    }

    #[test]
    fn every_relation_kind_and_level_is_listed_under_its_serde_name() {
        assert_names(
            &SkillRelation::ALL,
            &SkillRelation::ALL.map(SkillRelation::as_str),
        );
        assert_names(&SkillKind::ALL, &SkillKind::ALL.map(SkillKind::as_str));
        assert_names(&SkillLevel::ALL, &SkillLevel::ALL.map(SkillLevel::as_str));
        assert!(SkillLevel::ALL.is_sorted());
    }
}
