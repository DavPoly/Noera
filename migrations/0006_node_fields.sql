-- The JSON Schema of the extra fields of a type; NULL means the type has none.
ALTER TABLE node_types ADD COLUMN field_schema jsonb;

ALTER TABLE nodes ADD COLUMN fields jsonb NOT NULL DEFAULT '{}';
ALTER TABLE node_versions ADD COLUMN fields jsonb NOT NULL DEFAULT '{}';
