//! Limits and defaults of nodes.

/// Largest number of characters in a title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Largest number of characters in a body.
pub const MAX_BODY_CHARS: usize = 20_000;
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
/// Node type used when none is given.
pub const DEFAULT_NODE_TYPE: &str = "note";
/// Largest number of nodes a listing returns.
pub const MAX_LISTED_NODES: u32 = 500;
