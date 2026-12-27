//! The parts of one answer to a search.

use crate::graph::embedding_status::status_model::NotFullyEmbeddedNotes;
use crate::retrieval::search::search_model::SearchHit;

/// The results of a search and what they cannot show.
#[derive(Debug, Clone)]
pub struct SearchContext {
    /// Matching chunks, best first.
    pub hits: Vec<SearchHit>,
    /// The live notes that are missing from the search, wholly or in part.
    pub not_fully_embedded: NotFullyEmbeddedNotes,
}
