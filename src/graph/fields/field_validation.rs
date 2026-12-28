//! Checks of field values and of the schemas that describe them.

use jsonschema::{PatternOptions, Regex, ValidationError as SchemaViolation, Validator};
use serde_json::{Map, Value};
use tokio::task::JoinError;

use super::field_constants::{
    FIELDS_FIELD, MAX_FIELDS_CHARS, MAX_PATTERN_BYTES, MAX_SCHEMA_DEPTH, NO_FIELDS_REASON,
    NOT_AN_OBJECT_REASON, OBJECT_TYPE, PARTIAL_DATE_FORMAT, REFERENCE_KEYWORDS, REFERENCE_REASON,
    TOO_DEEP_REASON, TYPE_KEYWORD, UNCHECKED_REASON, WEB_URL_FORMAT,
};
use super::field_formats::{is_partial_date, is_web_url};
use crate::common::errors::{Error, ValidationError};
use crate::common::validation::check_text;

/// Checks that fields are not too long and can be stored.
///
/// # Errors
///
/// Returns [`ValidationError`] when their JSON has more than [`MAX_FIELDS_CHARS`]
/// characters, or a name or text holds a NUL character.
pub fn check_fields(fields: &Map<String, Value>) -> Result<(), ValidationError> {
    check_json(&Value::Object(fields.clone()))
}

/// Checks a schema for the fields of a type.
///
/// # Errors
///
/// Returns [`Error::Validation`] when it breaks the limits of [`check_fields`], and
/// [`Error::InvalidSchema`] when it is not a JSON Schema of `"type": "object"`, is nested
/// deeper than [`MAX_SCHEMA_DEPTH`] levels, holds a reference, or has a `pattern` that uses
/// lookaround or backreferences or compiles to more than [`MAX_PATTERN_BYTES`]. References
/// are found by name anywhere, so a property named `$ref` is refused too.
pub fn check_schema(schema: &Value) -> Result<(), Error> {
    check_json(schema)?;
    if schema.get(TYPE_KEYWORD).and_then(Value::as_str) != Some(OBJECT_TYPE) {
        return Err(invalid_schema(NOT_AN_OBJECT_REASON));
    }
    if is_deeper_than(schema, MAX_SCHEMA_DEPTH) {
        return Err(invalid_schema(TOO_DEEP_REASON));
    }
    if has_reference(schema) {
        return Err(invalid_schema(REFERENCE_REASON));
    }
    compile(schema).map(drop)
}

/// Checks the fields of a node against the schema of its type. A type without a schema
/// takes no fields.
///
/// # Errors
///
/// Returns [`Error::InvalidFields`] naming what is wrong and where, without the values, or
/// [`Error::InvalidSchema`] when the stored schema cannot be used.
pub fn check_against(schema: Option<&Value>, fields: &Map<String, Value>) -> Result<(), Error> {
    let Some(schema): Option<&Value> = schema else {
        return if fields.is_empty() {
            Ok(())
        } else {
            Err(Error::InvalidFields {
                reason: NO_FIELDS_REASON.to_owned(),
            })
        };
    };
    compile(schema)?
        .validate(&Value::Object(fields.clone()))
        .map_err(|violation: SchemaViolation| -> Error {
            Error::InvalidFields {
                reason: describe(&violation),
            }
        })
}

/// [`check_against`] on a thread meant for blocking work, as compiling a schema takes
/// processor time.
///
/// # Errors
///
/// Returns what [`check_against`] returns, or [`Error::InvalidSchema`] when the thread
/// panics or the runtime cancels it.
pub async fn check_against_blocking(
    schema: Option<Value>,
    fields: Map<String, Value>,
) -> Result<(), Error> {
    run_schema_work(move || -> Result<(), Error> { check_against(schema.as_ref(), &fields) }).await
}

/// Runs work that compiles a schema on a thread meant for blocking work.
///
/// # Errors
///
/// Returns what `work` returns, or [`Error::InvalidSchema`] when the thread panics or the
/// runtime cancels it.
pub async fn run_schema_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_: JoinError| -> Result<T, Error> {
            Err(invalid_schema(UNCHECKED_REASON))
        })
}

/// The validator of a schema, with every known `format` enforced and patterns limited in
/// engine and size.
fn compile(schema: &Value) -> Result<Validator, Error> {
    // The linear-time engine: a backtracking one can be made to run for very long.
    let patterns: PatternOptions<Regex> = PatternOptions::regex()
        .size_limit(MAX_PATTERN_BYTES)
        .dfa_size_limit(MAX_PATTERN_BYTES);
    jsonschema::options()
        .with_pattern_options(patterns)
        .with_format(PARTIAL_DATE_FORMAT, is_partial_date)
        .with_format(WEB_URL_FORMAT, is_web_url)
        .should_validate_formats(true)
        .build(schema)
        .map_err(|violation: SchemaViolation| -> Error { invalid_schema(&describe(&violation)) })
}

/// The refusal of a schema for this reason.
fn invalid_schema(reason: &str) -> Error {
    Error::InvalidSchema {
        reason: reason.to_owned(),
    }
}

/// Where and why a value was refused, with the value itself left out.
fn describe(violation: &SchemaViolation) -> String {
    let path: String = violation.instance_path().to_string();
    let reason: String = violation.masked().to_string();
    if path.is_empty() {
        reason
    } else {
        format!("at `{path}`: {reason}")
    }
}

/// The length and NUL checks shared by fields and schemas.
fn check_json(json: &Value) -> Result<(), ValidationError> {
    check_text(FIELDS_FIELD, &json.to_string(), MAX_FIELDS_CHARS)?;
    // The JSON text escapes a NUL, so the strings themselves are searched.
    if has_nul(json) {
        return Err(ValidationError::NulCharacter {
            field: FIELDS_FIELD,
        });
    }
    Ok(())
}

/// Whether any name or text in the value holds a NUL character.
fn has_nul(json: &Value) -> bool {
    match json {
        Value::String(text) => text.contains('\0'),
        Value::Array(items) => items.iter().any(has_nul),
        Value::Object(entries) => entries
            .iter()
            .any(|(name, value): (&String, &Value)| -> bool {
                name.contains('\0') || has_nul(value)
            }),
        _ => false,
    }
}

/// Whether arrays and objects nest beyond `levels`, the value itself being level 1.
fn is_deeper_than(json: &Value, levels: usize) -> bool {
    let children: Vec<&Value> = match json {
        Value::Array(items) => items.iter().collect(),
        Value::Object(entries) => entries.values().collect(),
        _ => return false,
    };
    let Some(below): Option<usize> = levels.checked_sub(1) else {
        return true;
    };
    children
        .into_iter()
        .any(|child: &Value| -> bool { is_deeper_than(child, below) })
}

/// Whether any object in the schema has a reference keyword as a name.
fn has_reference(schema: &Value) -> bool {
    match schema {
        Value::Array(items) => items.iter().any(has_reference),
        Value::Object(entries) => entries
            .iter()
            .any(|(name, value): (&String, &Value)| -> bool {
                REFERENCE_KEYWORDS.contains(&name.as_str()) || has_reference(value)
            }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn object(json: Value) -> Map<String, Value> {
        match json {
            Value::Object(entries) => entries,
            _ => Map::new(),
        }
    }

    /// Fields whose JSON has exactly `length` characters.
    fn fields_of_length(length: usize) -> Map<String, Value> {
        let around: usize = json!({ "a": "" }).to_string().len();
        object(json!({ "a": "é".repeat(length - around) }))
    }

    fn task_schema() -> Value {
        json!({
            "type": "object",
            "properties": { "done": { "type": "boolean" } },
            "required": ["done"]
        })
    }

    fn refusal(result: Result<(), Error>) -> String {
        result
            .err()
            .map_or_else(String::new, |error: Error| -> String { error.to_string() })
    }

    #[test]
    fn fields_are_limited_by_characters_of_their_json() {
        assert!(check_fields(&fields_of_length(MAX_FIELDS_CHARS)).is_ok());
        assert_eq!(
            check_fields(&fields_of_length(MAX_FIELDS_CHARS + 1)),
            Err(ValidationError::TooLong {
                field: FIELDS_FIELD,
                max: MAX_FIELDS_CHARS
            })
        );
    }

    #[test]
    fn nul_in_a_nested_name_or_text_is_refused() {
        for fields in [
            json!({ "a": [{ "b": "x\0" }] }),
            json!({ "a": { "\0": 1 } }),
        ] {
            assert_eq!(
                check_fields(&object(fields)),
                Err(ValidationError::NulCharacter {
                    field: FIELDS_FIELD
                })
            );
        }
        assert!(check_fields(&object(json!({ "a": "\\u0000" }))).is_ok());
    }

    #[test]
    fn schema_of_an_object_is_accepted() {
        assert!(check_schema(&task_schema()).is_ok());
    }

    /// Why a schema was refused as unusable, or nothing when it was not.
    fn schema_reason(schema: &Value) -> String {
        match check_schema(schema) {
            Err(Error::InvalidSchema { reason }) => reason,
            _ => String::new(),
        }
    }

    /// A schema whose objects are nested to this many levels, itself included.
    fn schema_of_depth(levels: usize) -> Value {
        let inner: Value = (2..levels).fold(json!({}), |inner: Value, _: usize| -> Value {
            json!({ "not": inner })
        });
        json!({ "type": "object", "not": inner })
    }

    #[test]
    fn schema_without_a_top_level_object_type_is_refused() {
        for schema in [json!({}), json!({ "type": "string" })] {
            assert_eq!(schema_reason(&schema), NOT_AN_OBJECT_REASON, "{schema}");
        }
    }

    #[test]
    fn schema_with_a_reference_or_a_property_named_like_one_is_refused() {
        for keyword in REFERENCE_KEYWORDS {
            for schema in [
                json!({ "type": "object", "properties": { "a": { keyword: "#" } } }),
                json!({ "type": "object", "properties": { keyword: { "type": "string" } } }),
            ] {
                assert_eq!(schema_reason(&schema), REFERENCE_REASON, "{schema}");
            }
        }
    }

    #[test]
    fn schema_is_limited_in_depth() {
        assert!(check_schema(&schema_of_depth(MAX_SCHEMA_DEPTH)).is_ok());
        assert_eq!(
            schema_reason(&schema_of_depth(MAX_SCHEMA_DEPTH + 1)),
            TOO_DEEP_REASON
        );
    }

    #[test]
    fn invalid_keyword_value_or_unknown_dialect_is_refused() {
        for (schema, expected) in [
            (json!({ "type": "object", "required": "done" }), "array"),
            (
                json!({ "type": "object", "$schema": "https://example.com/schema" }),
                "example.com",
            ),
        ] {
            let reason: String = schema_reason(&schema);

            assert!(reason.contains(expected), "{schema}: {reason}");
        }
    }

    #[test]
    fn pattern_needing_backtracking_or_too_large_is_refused() {
        for pattern in ["a(?=b)", "(?<!a)b", "(a)\\1", "\\p{L}{150}"] {
            let schema: Value = json!({
                "type": "object",
                "properties": { "a": { "type": "string", "pattern": pattern } }
            });

            let reason: String = schema_reason(&schema);

            assert!(reason.contains("regex"), "{pattern}: {reason}");
        }
    }

    #[test]
    fn many_large_patterns_are_refused() {
        let properties: Map<String, Value> = (0..100)
            .map(|index: usize| -> (String, Value) {
                let pattern: String = format!("\\p{{L}}{{150}}{index}");
                (index.to_string(), json!({ "pattern": pattern }))
            })
            .collect();
        let schema: Value = json!({ "type": "object", "properties": properties });

        let reason: String = schema_reason(&schema);

        assert!(reason.contains("regex"), "{reason}");
    }

    #[test]
    fn schema_text_is_limited_like_fields() {
        assert!(matches!(
            check_schema(&json!({ "type": "object", "title": "a\0" })),
            Err(Error::Validation(ValidationError::NulCharacter { .. }))
        ));
        assert!(matches!(
            check_schema(&json!({ "type": "object", "title": "a".repeat(MAX_FIELDS_CHARS) })),
            Err(Error::Validation(ValidationError::TooLong { .. }))
        ));
    }

    #[test]
    fn refusal_names_the_field_and_leaves_out_its_value() {
        let fields: Map<String, Value> = object(json!({ "done": "private-content" }));

        let message: String = refusal(check_against(Some(&task_schema()), &fields));

        assert!(message.contains("/done"), "{message}");
        assert!(message.contains("boolean"), "{message}");
        assert!(!message.contains("private-content"), "{message}");
    }

    #[test]
    fn missing_required_field_is_named() {
        let message: String = refusal(check_against(Some(&task_schema()), &Map::new()));

        assert!(message.contains("done"), "{message}");
    }

    #[test]
    fn standard_format_is_enforced_and_unknown_format_is_not() {
        let schema: Value = json!({
            "type": "object",
            "properties": { "a": { "format": "email" }, "b": { "format": "made-up" } }
        });
        let bad_email: Map<String, Value> = object(json!({ "a": "nobody" }));
        let unknown: Map<String, Value> = object(json!({ "b": "anything" }));

        assert!(refusal(check_against(Some(&schema), &bad_email)).contains("email"));
        assert!(check_against(Some(&schema), &unknown).is_ok());
    }

    #[test]
    fn type_without_a_schema_takes_only_empty_fields() {
        assert!(check_against(None, &Map::new()).is_ok());
        assert!(matches!(
            check_against(None, &object(json!({ "a": 1 }))),
            Err(Error::InvalidFields { reason }) if reason == NO_FIELDS_REASON
        ));
    }
}
