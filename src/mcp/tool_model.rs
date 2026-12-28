//! Inputs and outputs of the tools, from which their JSON schemas are generated.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::types::chrono::{DateTime, Utc};

use super::embedding_status_model::{EmbeddingStatusOutput, NotFullyEmbeddedOutput};
use crate::graph::embedding_status::status_model::EmbeddingState;
use crate::graph::node_constants::{DEFAULT_NODE_TYPE, MAX_BODY_CHARS, MAX_TITLE_CHARS};
use crate::graph::node_model::Node;
use crate::graph::search_context::context_model::{RelatedChunk, SearchContext};
use crate::retrieval::search::search_constants::{
    DEFAULT_RESULT_LIMIT, MAX_QUERY_CHARS, MAX_RESULT_LIMIT,
};
use crate::retrieval::search::search_model::SearchHit;

/// Input of `create_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateNodeInput {
    /// Kind of node.
    #[serde(rename = "type", default = "default_node_type")]
    pub node_type: String,
    /// Short, specific name of the node. Must not be blank.
    #[schemars(length(min = 1, max = MAX_TITLE_CHARS))]
    pub title: String,
    /// Full text to remember. May be empty.
    #[schemars(length(max = MAX_BODY_CHARS))]
    pub body: String,
    /// Extra fields, as the type's schema describes them.
    pub fields: Option<Map<String, Value>>,
}

fn default_node_type() -> String {
    DEFAULT_NODE_TYPE.to_owned()
}

/// Output of `create_node` and of every tool that changes a node.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SavedNodeOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Version number.
    pub revision: i32,
    /// Whether `search` can find the node yet.
    pub embedding_status: EmbeddingStatusOutput,
}

impl SavedNodeOutput {
    /// Describes a node that was saved.
    #[must_use]
    pub fn new(node: Node, state: EmbeddingState) -> Self {
        Self {
            id: node.id.to_string(),
            node_type: node.node_type,
            title: node.title,
            revision: node.revision,
            embedding_status: state.into(),
        }
    }
}

/// Input of `get_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetNodeInput {
    /// Identifier of the node, a UUID.
    pub id: String,
}

/// Output of `get_node`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NodeOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Full text.
    pub body: String,
    /// Extra fields of the type.
    pub fields: Map<String, Value>,
    /// Version number.
    pub revision: i32,
    /// When the node was saved (RFC 3339, UTC).
    pub created_at: String,
    /// When the node last changed (RFC 3339, UTC).
    pub updated_at: String,
    /// When the node was deleted, or null.
    pub deleted_at: Option<String>,
    /// Whether `search` can find the node.
    pub embedding_status: EmbeddingStatusOutput,
}

impl NodeOutput {
    /// Describes a node and its embedding.
    #[must_use]
    pub fn new(node: Node, state: EmbeddingState) -> Self {
        Self {
            id: node.id.to_string(),
            node_type: node.node_type,
            title: node.title,
            body: node.body,
            fields: node.fields,
            revision: node.revision,
            created_at: node.created_at.to_rfc3339(),
            updated_at: node.updated_at.to_rfc3339(),
            deleted_at: node
                .deleted_at
                .map(|time: DateTime<Utc>| -> String { time.to_rfc3339() }),
            embedding_status: state.into(),
        }
    }
}

/// Input of `search`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchInput {
    /// What to look for, as a sentence or phrase. Must not be blank.
    #[schemars(length(min = 1, max = MAX_QUERY_CHARS))]
    pub query: String,
    /// Largest number of results.
    #[serde(default = "default_result_limit")]
    #[schemars(range(min = 1, max = MAX_RESULT_LIMIT))]
    pub limit: u32,
}

fn default_result_limit() -> u32 {
    DEFAULT_RESULT_LIMIT
}

/// Output of `search`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchOutput {
    /// Matching chunks, best first.
    pub results: Vec<SearchResultOutput>,
    /// Text the search could not compare yet, from notes related to the results.
    pub related_unembedded_chunks: Vec<RelatedChunkOutput>,
    /// Notes that are missing from the search, wholly or in part.
    pub not_fully_embedded: NotFullyEmbeddedOutput,
}

impl From<SearchContext> for SearchOutput {
    fn from(context: SearchContext) -> Self {
        Self {
            results: context.hits.into_iter().map(Into::into).collect(),
            related_unembedded_chunks: context
                .related_unembedded_chunks
                .into_iter()
                .map(Into::into)
                .collect(),
            not_fully_embedded: context.not_fully_embedded.into(),
        }
    }
}

/// How a related chunk's note is tied to the results.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RelatedBy {
    /// The note is one of the results.
    SameNote,
    /// The note is directly connected to a result.
    LinkedNote,
}

/// One chunk that is not embedded, related to the results of `search`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RelatedChunkOutput {
    /// Identifier of the node.
    pub node_id: String,
    /// Name of the node.
    pub title: String,
    /// Headings the text is under, outermost first.
    pub heading_path: Vec<String>,
    /// Text of the chunk.
    pub content: String,
    /// `same_note` or `linked_note`.
    pub related_by: RelatedBy,
}

impl From<RelatedChunk> for RelatedChunkOutput {
    fn from(chunk: RelatedChunk) -> Self {
        let related_by: RelatedBy = if chunk.is_linked {
            RelatedBy::LinkedNote
        } else {
            RelatedBy::SameNote
        };
        Self {
            node_id: chunk.node_id.to_string(),
            title: chunk.title,
            heading_path: chunk.heading_path,
            content: chunk.content,
            related_by,
        }
    }
}

/// One result of `search`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchResultOutput {
    /// Identifier of the node.
    pub node_id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Matching text of the node.
    pub chunk: String,
    /// Cosine similarity to the query; higher is closer.
    pub score: f64,
}

impl From<SearchHit> for SearchResultOutput {
    fn from(hit: SearchHit) -> Self {
        Self {
            node_id: hit.node_id.to_string(),
            node_type: hit.node_type,
            title: hit.title,
            chunk: hit.chunk,
            score: hit.score,
        }
    }
}
