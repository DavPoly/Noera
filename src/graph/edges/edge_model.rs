//! Shapes of connections and the validation of new ones.

use schemars::JsonSchema;
use serde::Serialize;
use uuid::Uuid;

use super::edge_constants::{MAX_DEPTH, MAX_NOTE_CHARS};
use crate::common::errors::ValidationError;
use crate::common::validation::{check_name, check_trimmed};
use crate::graph::fields::field_formats::check_period;

/// What tells one connection from another: its two ends and its relation.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ConnectionKey {
    pub(super) source_id: Uuid,
    pub(super) target_id: Uuid,
    pub(super) relation: String,
}

impl ConnectionKey {
    /// Checks the relation name and that the ends differ.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the relation does not follow the rule of type
    /// names, or both ends are the same node.
    pub fn new(source_id: Uuid, target_id: Uuid, relation: &str) -> Result<Self, ValidationError> {
        check_name("relation", relation)?;
        if source_id == target_id {
            return Err(ValidationError::SelfConnection);
        }
        Ok(Self {
            source_id,
            target_id,
            relation: relation.to_owned(),
        })
    }

    /// Both ends, each named by its input.
    pub(super) fn ends(&self) -> [(&'static str, Uuid); 2] {
        [("from", self.source_id), ("to", self.target_id)]
    }

    /// Node the connection starts at.
    #[must_use]
    pub fn source_id(&self) -> Uuid {
        self.source_id
    }

    /// Node the connection points to.
    #[must_use]
    pub fn target_id(&self) -> Uuid {
        self.target_id
    }

    /// Name of the relationship.
    #[must_use]
    pub fn relation(&self) -> &str {
        &self.relation
    }
}

/// A walk along connections that passed validation.
#[derive(Debug, Clone)]
pub struct NeighborRequest {
    pub(super) start_id: Uuid,
    pub(super) depth: u32,
}

impl NeighborRequest {
    /// Checks the number of steps.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the depth is not 1 to [`MAX_DEPTH`].
    pub fn new(start_id: Uuid, depth: u32) -> Result<Self, ValidationError> {
        if !(1..=MAX_DEPTH).contains(&depth) {
            return Err(ValidationError::OutOfRange {
                field: "depth",
                min: 1,
                max: MAX_DEPTH,
            });
        }
        Ok(Self { start_id, depth })
    }
}

/// A node reached from the start, and the connection that reached it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Neighbor {
    /// Identifier of the node.
    pub id: Uuid,
    /// Name of the node type.
    pub node_type: String,
    /// Short name of the node.
    pub title: String,
    /// Fewest steps from the start.
    pub distance: i32,
    /// The connection that reached the node.
    #[sqlx(flatten)]
    pub connection: ConnectionKey,
    /// Why and when the two are connected.
    #[sqlx(flatten)]
    pub details: ConnectionDetails,
    /// How many nodes were reached, including those left out.
    pub(super) total: i64,
}

/// The result of a walk.
#[derive(Debug, Clone)]
pub struct Neighborhood {
    /// Nearest first, then by title and id, at most
    /// [`MAX_NEIGHBORS`](super::edge_constants::MAX_NEIGHBORS).
    pub neighbors: Vec<Neighbor>,
    /// How many nodes were reached, including those left out.
    pub total: i64,
}

/// Why two nodes are connected and when that held, checked.
#[derive(Debug, Clone, Serialize, JsonSchema, sqlx::FromRow)]
pub struct ConnectionDetails {
    /// Why the two are connected.
    pub(super) note: Option<String>,
    /// When it began.
    #[sqlx(rename = "start_date")]
    pub(super) start: Option<String>,
    /// When it ended.
    #[sqlx(rename = "end_date")]
    pub(super) end: Option<String>,
}

impl ConnectionDetails {
    /// Trims and checks the note, and checks the dates. The end may precede the start.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the trimmed note is blank, longer than
    /// [`MAX_NOTE_CHARS`] or holds a NUL character, or a date is not a partial date that
    /// exists.
    pub fn new(
        note: Option<&str>,
        start: Option<String>,
        end: Option<String>,
    ) -> Result<Self, ValidationError> {
        let note: Option<String> = note
            .map(|text: &str| -> Result<String, ValidationError> {
                check_trimmed("note", text, MAX_NOTE_CHARS)
            })
            .transpose()?;
        check_period(start.as_deref(), end.as_deref())?;
        Ok(Self { note, start, end })
    }

    /// Why the two are connected, if that was given.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[cfg(test)]
mod tests {
    // A failed expectation is how a test fails.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn key(relation: &str) -> Result<ConnectionKey, ValidationError> {
        ConnectionKey::new(Uuid::from_u128(1), Uuid::from_u128(2), relation)
    }

    #[test]
    fn relation_outside_the_type_name_rule_is_rejected() {
        assert!(key("Depends on").is_err());
    }

    #[test]
    fn node_cannot_be_connected_to_itself() {
        let id: Uuid = Uuid::from_u128(1);

        let error: Option<ValidationError> = ConnectionKey::new(id, id, "cites").err();

        assert_eq!(error, Some(ValidationError::SelfConnection));
    }

    fn details(note: &str) -> Result<ConnectionDetails, ValidationError> {
        ConnectionDetails::new(Some(note), None, None)
    }

    #[test]
    fn note_is_trimmed_before_the_length_limit_applies() {
        let longest: String = "é".repeat(MAX_NOTE_CHARS);

        let checked: ConnectionDetails = details(&format!(" {longest}\n")).unwrap();

        assert_eq!(checked.note(), Some(longest.as_str()));
    }

    #[test]
    fn blank_or_too_long_note_is_rejected() {
        for note in [" \n", &"é".repeat(MAX_NOTE_CHARS + 1)] {
            assert!(details(note).is_err());
        }
    }
}
