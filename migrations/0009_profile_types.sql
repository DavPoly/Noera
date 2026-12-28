-- Profile types. A type the user already defined under one of these names is kept, and gets
-- the schema below only if it has none. An entry without `end` is ongoing.
INSERT INTO node_types (name, description, field_schema)
SELECT
    profile.name,
    profile.description,
    jsonb_build_object(
        'type', 'object',
        'additionalProperties', false,
        'required', profile.required,
        'properties', profile.properties
    )
FROM (
    SELECT
        '{"type": "string", "maxLength": 200}'::jsonb AS text,
        date,
        date || '{"description": "Left out while ongoing"}' AS end_date,
        '{"type": "string", "minLength": 1, "maxLength": 200}'::jsonb AS required_text,
        $${
            "type": "string",
            "format": "web-url",
            "maxLength": 2000,
            "pattern": "^https?://[^\\s/?#][^\\s]*$"
        }$$::jsonb AS url
    FROM (
        SELECT $${
            "type": "string",
            "format": "partial-date",
            "pattern": "^[0-9]{4}(-(0[1-9]|1[0-2])(-(0[1-9]|[12][0-9]|3[01]))?)?$"
        }$$::jsonb AS date
    ) AS dates
) AS field
CROSS JOIN LATERAL (
    VALUES
        (
            'work',
            'A job or position the user holds or held; no `end` means ongoing',
            '["organization"]'::jsonb,
            jsonb_build_object(
                'organization', field.required_text, 'role', field.text, 'location', field.text,
                'start', field.date, 'end', field.end_date
            )
        ),
        (
            'education',
            'Studies at a school or university; no `end` means ongoing',
            '["institution"]',
            jsonb_build_object(
                'institution', field.required_text, 'degree', field.text,
                'field_of_study', field.text, 'start', field.date, 'end', field.end_date
            )
        ),
        (
            'project',
            'Something the user builds or built; no `end` means ongoing',
            '[]',
            jsonb_build_object(
                'role', field.text, 'url', field.url,
                'start', field.date, 'end', field.end_date
            )
        ),
        (
            'certification',
            'A certificate or licence the user earned',
            '["issuer"]',
            jsonb_build_object(
                'issuer', field.required_text, 'issued', field.date,
                'expires', field.date, 'url', field.url
            )
        ),
        (
            'volunteering',
            'Unpaid work for an organization or cause; no `end` means ongoing',
            '["organization"]',
            jsonb_build_object(
                'organization', field.required_text, 'role', field.text,
                'start', field.date, 'end', field.end_date
            )
        ),
        (
            'achievement',
            'An award, a result or a milestone worth remembering',
            '[]',
            jsonb_build_object('date', field.date, 'awarded_by', field.text)
        ),
        (
            'hobby',
            'Something the user does for enjoyment',
            '[]',
            jsonb_build_object('since', field.date)
        ),
        (
            'personal_history',
            'An event or period of the user''s life that no other type covers: `date` for a '
            'one-time event, `start` and `end` for a period, ongoing without `end`',
            '[]',
            jsonb_build_object(
                'place', field.text,
                'date', field.date || '{"description": "When a one-time event happened"}',
                'start', field.date || '{"description": "When a period began"}',
                'end', field.date
                    || '{"description": "When a period ended; left out while ongoing"}'
            )
        )
) AS profile (name, description, required, properties)
ON CONFLICT (name) DO UPDATE SET field_schema = EXCLUDED.field_schema
WHERE node_types.field_schema IS NULL;
