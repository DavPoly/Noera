//! Shapes of skill links and the validation of new ones.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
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

    /// Whether no detail was given.
    pub(super) fn is_empty(&self) -> bool {
        self.start.is_none() && self.end.is_none() && self.proof.is_none()
    }

    /// The start, end and proof as they are saved.
    #[must_use]
    pub fn into_parts(self) -> (Option<String>, Option<String>, Option<String>) {
        (self.start, self.end, self.proof)
    }
}
