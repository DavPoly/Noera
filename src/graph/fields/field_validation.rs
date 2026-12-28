//! Checks of field values and of the schemas that describe them.

use jsonschema::{ValidationError as SchemaViolation, Validator};
use serde_json::{Map, Value};

use super::field_constants::{FIELDS_FIELD, MAX_FIELDS_CHARS, REFERENCE_KEYWORDS};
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
/// [`Error::InvalidSchema`] when it is not a JSON Schema of `"type": "object"`, or holds a
/// reference.
pub fn check_schema(schema: &Value) -> Result<(), Error> {
    check_json(schema)?;
    if schema.get("type").and_then(Value::as_str) != Some("object") {
        return Err(invalid_schema("the top-level `type` must be \"object\""));
    }
    if has_reference(schema) {
        return Err(invalid_schema(
            "references such as `$ref` are not supported",
        ));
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
                reason: "this type takes no fields".to_owned(),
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

fn compile(schema: &Value) -> Result<Validator, Error> {
    jsonschema::validator_for(schema)
        .map_err(|violation: SchemaViolation| -> Error { invalid_schema(&describe(&violation)) })
}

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

    #[test]
    fn unusable_schemas_are_refused() {
        for schema in [
            json!({}),
            json!({ "type": "string" }),
            json!({ "type": "object", "required": "done" }),
            json!({ "type": "object", "properties": { "a": { "$ref": "#" } } }),
            json!({ "type": "object", "$schema": "https://example.com/schema" }),
            json!({ "type": "object", "title": "a\0" }),
            json!({ "type": "object", "title": "a".repeat(MAX_FIELDS_CHARS) }),
        ] {
            assert!(check_schema(&schema).is_err(), "{schema}");
        }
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
    fn type_without_a_schema_takes_only_empty_fields() {
        assert!(check_against(None, &Map::new()).is_ok());
        assert!(check_against(None, &object(json!({ "a": 1 }))).is_err());
    }
}
