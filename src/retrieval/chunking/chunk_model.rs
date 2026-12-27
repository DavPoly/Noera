//! The shape of one chunk.

/// A part of a Markdown body that is small enough to embed on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// Titles of the headings that all the chunk's text is under, outermost first. Empty
    /// when it is under none.
    pub heading_path: Vec<String>,
    /// Source text of the body, the heading line included. A chunk shared by several sections
    /// may begin with added lines for headings above them.
    pub content: String,
}
