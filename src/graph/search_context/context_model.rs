//! The parts of one answer to a search.

use uuid::Uuid;

use crate::graph::embedding_status::status_model::NotFullyEmbeddedNotes;
use crate::retrieval::search::search_model::SearchHit;

/// A chunk without a vector, of a result node or of a node connected to one.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RelatedChunk {
    /// Node the chunk belongs to.
    pub node_id: Uuid,
    /// Title of the node.
    pub title: String,
    /// Titles of the headings the chunk is under, outermost first.
    pub heading_path: Vec<String>,
    /// Text of the chunk.
    pub content: String,
    /// Whether the node is only connected to a result node, not one itself.
    pub is_linked: bool,
}

/// The results of a search and what they cannot show.
#[derive(Debug, Clone)]
pub struct SearchContext {
    /// Matching chunks, best first.
    pub hits: Vec<SearchHit>,
    /// Chunks the search could not compare, related to the results.
    pub related_unembedded_chunks: Vec<RelatedChunk>,
    /// The live notes that are missing from the search, wholly or in part.
    pub not_fully_embedded: NotFullyEmbeddedNotes,
}
