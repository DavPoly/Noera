//! Limits of extra fields and their schemas.

/// Largest number of characters in the JSON of a node's fields, or of a type's schema.
pub const MAX_FIELDS_CHARS: usize = 4_000;

/// Name of the fields and schema inputs in validation errors.
pub const FIELDS_FIELD: &str = "fields";

/// Schema keywords that are refused: references can recurse or multiply without end.
pub const REFERENCE_KEYWORDS: [&str; 3] = ["$ref", "$dynamicRef", "$recursiveRef"];
