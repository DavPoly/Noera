-- Refuse due dates that do not exist and badly formed URLs. Only a schema still as seeded
-- changes: one that the user defined is kept.
UPDATE node_types
SET field_schema = jsonb_set(field_schema, '{properties,due,format}', '"partial-date"')
WHERE name = 'todo' AND field_schema = $${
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
}$$::jsonb;

UPDATE node_types
SET field_schema = jsonb_set(field_schema, '{properties,url,format}', '"web-url"')
WHERE name = 'link' AND field_schema = $${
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
}$$::jsonb;
