-- Skill levels are names instead of 1 to 5. Only a skill type that still has the seeded schema
-- is changed. A schema the user defined is kept, as are the nodes under it.
CREATE OR REPLACE FUNCTION pg_temp.name_level(fields jsonb) RETURNS jsonb LANGUAGE sql AS $$
    SELECT CASE
        WHEN fields->'level' IN ('1', '2', '3', '4', '5') THEN jsonb_set(fields, '{level}',
            to_jsonb((ARRAY['beginner', 'basic', 'intermediate', 'advanced', 'expert'])
                [(fields->>'level')::numeric::int]))
        ELSE fields
    END
$$;

-- Earlier versions change too, so that reverting cannot bring a number back.
WITH changed AS (
    UPDATE node_types
    SET field_schema = jsonb_set(field_schema, '{properties,level}', $${
        "enum": ["beginner", "basic", "intermediate", "advanced", "expert"],
        "description": "A beginner needs help, an expert is one others turn to"
    }$$)
    WHERE name = 'skill' AND field_schema = $${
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
    }$$::jsonb
    RETURNING name
), current AS (
    UPDATE nodes SET fields = pg_temp.name_level(fields)
    FROM changed WHERE nodes.node_type = changed.name
)
UPDATE node_versions SET fields = pg_temp.name_level(node_versions.fields)
FROM nodes, changed
WHERE node_versions.node_id = nodes.id AND nodes.node_type = changed.name;
