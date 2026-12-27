//! Limits and defaults of nodes.

/// Largest number of characters in a title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Largest number of characters in a body.
pub const MAX_BODY_CHARS: usize = 20_000;
/// Node type used when none is given.
pub const DEFAULT_NODE_TYPE: &str = "note";
/// Largest number of nodes a listing returns.
pub const MAX_LISTED_NODES: u32 = 500;
