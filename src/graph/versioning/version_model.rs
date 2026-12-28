//! Shapes of changes to nodes.

use serde_json::{Map, Value};
use sqlx::types::chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::common::errors::ValidationError;
use crate::graph::fields::field_validation::check_fields;
use crate::graph::node_model::{check_body, check_title};

/// The node a change is meant for, as the caller last saw it.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// Identifier of the node.
    pub id: Uuid,
    /// Revision the node must be at for the change to happen.
    pub expected_revision: i32,
}

/// What a node holds, the part that a change rewrites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    /// Short name of the node.
    pub title: String,
    /// Full text.
    pub body: String,
    /// Extra fields of the type.
    pub fields: Map<String, Value>,
}

/// New values for a node that passed validation.
#[derive(Debug, Clone)]
pub struct NodeEdit {
    title: Option<String>,
    body: Option<String>,
    fields: Option<Map<String, Value>>,
}

impl NodeEdit {
    /// Checks the new values; a value left out stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when no value is given, or one breaks the limits that
    /// apply to a new node.
    pub fn new(
        title: Option<String>,
        body: Option<String>,
        fields: Option<Map<String, Value>>,
    ) -> Result<Self, ValidationError> {
        if title.is_none() && body.is_none() && fields.is_none() {
            return Err(ValidationError::NothingToChange);
        }
        title.as_deref().map(check_title).transpose()?;
        body.as_deref().map(check_body).transpose()?;
        fields.as_ref().map(check_fields).transpose()?;
        Ok(Self {
            title,
            body,
            fields,
        })
    }

    /// The new fields, if the change gives any.
    #[must_use]
    pub fn fields(&self) -> Option<&Map<String, Value>> {
        self.fields.as_ref()
    }

    /// Whether the change gives a title or a body, the text that is embedded.
    #[must_use]
    pub fn gives_text(&self) -> bool {
        self.title.is_some() || self.body.is_some()
    }

    /// The content after the change, given the content before it.
    #[must_use]
    pub fn apply(self, before: Content) -> Content {
        Content {
            title: self.title.unwrap_or(before.title),
            body: self.body.unwrap_or(before.body),
            fields: self.fields.unwrap_or(before.fields),
        }
    }
}

/// One version of a node, without its body.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct VersionSummary {
    /// Version number.
    pub revision: i32,
    /// Title at that revision.
    pub title: String,
    /// When that revision was made.
    pub updated_at: DateTime<Utc>,
    /// Whether the node was deleted at that revision.
    pub deleted: bool,
}

/// One version of a node with its body.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Version {
    /// Everything but the body.
    #[sqlx(flatten)]
    pub summary: VersionSummary,
    /// Full text at that revision.
    pub body: String,
    /// Extra fields at that revision.
    #[sqlx(json)]
    pub fields: Map<String, Value>,
}

/// What a node was over time.
#[derive(Debug, Clone)]
pub struct History {
    /// Revision the node is at now.
    pub current_revision: i32,
    /// The newest versions, the current one first.
    pub versions: Vec<VersionSummary>,
    /// The one version asked for in full.
    pub version: Option<Version>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_without_values_is_rejected() {
        let error: Option<ValidationError> = NodeEdit::new(None, None, None).err();

        assert_eq!(error, Some(ValidationError::NothingToChange));
    }

    #[test]
    fn blank_title_is_rejected() {
        let error: Option<ValidationError> = NodeEdit::new(Some(" ".to_owned()), None, None).err();

        assert_eq!(error, Some(ValidationError::Blank { field: "title" }));
    }

    #[test]
    fn value_left_out_is_kept() {
        let edit: Option<NodeEdit> = NodeEdit::new(None, Some(String::new()), None).ok();
        let before: Content = Content {
            title: "Old".to_owned(),
            body: "Body".to_owned(),
            fields: Map::from_iter([("done".to_owned(), Value::Bool(true))]),
        };

        let changed: Option<Content> =
            edit.map(|edit: NodeEdit| -> Content { edit.apply(before.clone()) });

        let expected: Content = Content {
            body: String::new(),
            ..before
        };
        assert_eq!(changed, Some(expected));
    }
}
