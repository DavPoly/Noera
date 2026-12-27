//! Limits of chunks and how they are titled.

/// Largest number of characters of text in a chunk, not counting the indentation before it.
/// The memory and time to embed one chunk grow steeply with its length.
pub const MAX_CHUNK_CHARS: usize = 1_500;
/// A chunk of fewer characters takes in neighbouring sections when they fit, as very short
/// chunks carry little meaning.
pub const MIN_CHUNK_CHARS: usize = 500;
/// Largest number of chunks of a note, as each one costs a model call.
pub const MAX_CHUNKS: usize = 100;
/// Largest number of characters of headings embedded with a chunk, so that they never
/// push it past the model's token limit.
pub const MAX_HEADING_PATH_CHARS: usize = 200;
/// Comes between the title and each heading in the embedded title of a chunk.
pub const HEADING_SEPARATOR: &str = " > ";
