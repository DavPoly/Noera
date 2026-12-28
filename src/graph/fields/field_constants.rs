//! Limits of extra fields and their schemas.

/// Largest number of characters in the JSON of a node's fields, or of a type's schema.
pub const MAX_FIELDS_CHARS: usize = 4_000;

/// Name of the fields and schema inputs in validation errors.
pub const FIELDS_FIELD: &str = "fields";

/// Schema keywords that are refused: references can recurse or multiply without end.
/// A property with one of these names is refused too.
pub const REFERENCE_KEYWORDS: [&str; 3] = ["$ref", "$dynamicRef", "$recursiveRef"];

/// Deepest nesting of objects and arrays in a schema; the schema itself is the first level.
pub const MAX_SCHEMA_DEPTH: usize = 8;

/// Largest size in bytes of one compiled `pattern`, and of its matching cache.
pub const MAX_PATTERN_BYTES: usize = 256 * 1024;

/// Format of a year, a year and month, or a date that exists: YYYY, YYYY-MM or YYYY-MM-DD.
pub const PARTIAL_DATE_FORMAT: &str = "partial-date";

/// Format of the URL of a web page.
pub const WEB_URL_FORMAT: &str = "web-url";

/// Schemes that a [`WEB_URL_FORMAT`] value may have.
pub const WEB_URL_SCHEMES: [&str; 2] = ["http", "https"];

/// Keyword that names the type of a value.
pub const TYPE_KEYWORD: &str = "type";

/// The only top-level type of a schema.
pub const OBJECT_TYPE: &str = "object";

/// Why a schema whose top-level type is not [`OBJECT_TYPE`] is refused.
pub const NOT_AN_OBJECT_REASON: &str = "the top-level `type` must be \"object\"";

/// Why a schema with one of the [`REFERENCE_KEYWORDS`] is refused.
pub const REFERENCE_REASON: &str = "references such as `$ref` are not supported";

/// Why a schema nested deeper than [`MAX_SCHEMA_DEPTH`] is refused.
pub const TOO_DEEP_REASON: &str = "it is nested too deeply";

/// Why fields are refused for a type without a schema.
pub const NO_FIELDS_REASON: &str = "this type takes no fields";

/// Why a schema is refused when its check did not finish.
pub const UNCHECKED_REASON: &str = "it could not be checked";
