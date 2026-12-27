//! Limits of passages and how they are titled.

/// Largest number of characters of text in a passage, not counting the indentation before it.
/// The memory and time to embed one passage grow steeply with its length.
pub const MAX_PASSAGE_CHARS: usize = 1_500;
/// Largest number of passages of a note, as each one costs a model call.
pub const MAX_PASSAGES: usize = 100;
/// Largest number of characters of headings embedded with a passage, so that they never
/// push it past the model's token limit.
pub const MAX_HEADING_PATH_CHARS: usize = 200;
/// Comes between the title and each heading in the embedded title of a passage.
pub const HEADING_SEPARATOR: &str = " > ";
