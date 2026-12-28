-- Skills. A type the user already defined as `skill` is kept, and gets the schema below only
-- if it has none.
INSERT INTO node_types (name, description, field_schema)
VALUES
    ('skill', 'Something the user can do; the title is the skill''s name', $${
        "type": "object",
        "additionalProperties": false,
        "required": ["kind"],
        "properties": {
            "kind": { "enum": ["technical", "tool", "spoken_language", "soft"] },
            "level": {
                "type": "integer",
                "minimum": 1,
                "maximum": 5,
                "description": "1 is a beginner who needs help, 5 an expert others turn to"
            }
        }
    }$$)
ON CONFLICT (name) DO UPDATE SET field_schema = EXCLUDED.field_schema
WHERE node_types.field_schema IS NULL;
