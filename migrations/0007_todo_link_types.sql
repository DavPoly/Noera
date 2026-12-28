-- To-dos and web links. A type the user already defined under either name is kept, and gets
-- the schema below only if it has none.
INSERT INTO node_types (name, description, field_schema)
VALUES
    ('todo', 'Something to be done', $${
        "type": "object",
        "additionalProperties": false,
        "required": ["status"],
        "properties": {
            "status": { "enum": ["open", "done", "dropped"] },
            "due": {
                "type": "string",
                "pattern": "^[0-9]{4}(-(0[1-9]|1[0-2])(-(0[1-9]|[12][0-9]|3[01]))?)?$"
            }
        }
    }$$),
    ('link', 'A web page worth keeping', $${
        "type": "object",
        "additionalProperties": false,
        "required": ["url"],
        "properties": {
            "url": {
                "type": "string",
                "maxLength": 2000,
                "pattern": "^https?://[^\\s/?#][^\\s]*$"
            }
        }
    }$$)
ON CONFLICT (name) DO UPDATE SET field_schema = EXCLUDED.field_schema
WHERE node_types.field_schema IS NULL;
