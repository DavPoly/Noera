//! The shape of one chunk.

/// A part of a Markdown body that is small enough to embed on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// Titles of the enclosing headings and of the chunk's own heading, outermost first.
    /// Empty before the first heading.
    pub heading_path: Vec<String>,
    /// Source text of the body, the heading line included.
    pub content: String,
}
