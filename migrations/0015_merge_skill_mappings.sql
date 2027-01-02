-- Skill mappings become connections from the skill, named `used`, `learned` or `taught`, with
-- the proof as the note. Nothing is lost: a row that gives way to another is kept, removed.
INSERT INTO edge_types (name)
SELECT DISTINCT relation FROM skill_mappings
ON CONFLICT (name) DO NOTHING;

-- Connections of these names that end at a skill and start elsewhere, which are turned around.
CREATE TEMP TABLE reversed_edges ON COMMIT DROP AS
SELECT edges.id
FROM edges
JOIN nodes AS source ON source.id = edges.source_id
JOIN nodes AS target ON target.id = edges.target_id
WHERE edges.relation IN ('used', 'learned', 'taught')
    AND source.node_type <> 'skill' AND target.node_type = 'skill';

-- Everything live that says the same once turned around: at most one mapping, one connection
-- from the skill and one to it. A connection has a NULL `edge_id` when it is a mapping.
CREATE TEMP TABLE live_claims ON COMMIT DROP AS
SELECT skill_id, relation, node_id, NULL::uuid AS edge_id, false AS is_reversed,
    proof AS note, start_date, end_date, created_at
FROM skill_mappings
WHERE deleted_at IS NULL
UNION ALL
SELECT
    CASE WHEN reversed_edges.id IS NULL THEN source_id ELSE target_id END,
    relation,
    CASE WHEN reversed_edges.id IS NULL THEN target_id ELSE source_id END,
    edges.id, reversed_edges.id IS NOT NULL, note, start_date, end_date, created_at
FROM edges
LEFT JOIN reversed_edges ON reversed_edges.id = edges.id
WHERE deleted_at IS NULL AND relation IN ('used', 'learned', 'taught')
    AND EXISTS (SELECT 1 FROM nodes WHERE nodes.id IN (source_id, target_id)
        AND node_type = 'skill');

CREATE TEMP TABLE collisions ON COMMIT DROP AS
SELECT skill_id, relation, node_id,
    bool_or(edge_id IS NULL) AS has_mapping,
    -- The first value given, the connection from the skill before the reversed one.
    (array_agg(note ORDER BY is_reversed) FILTER (WHERE note IS NOT NULL))[1] AS note,
    (array_agg(start_date ORDER BY is_reversed) FILTER (WHERE start_date IS NOT NULL))[1]
        AS start_date,
    (array_agg(end_date ORDER BY is_reversed) FILTER (WHERE end_date IS NOT NULL))[1]
        AS end_date,
    (array_agg(created_at ORDER BY is_reversed))[1] AS created_at
FROM live_claims
GROUP BY skill_id, relation, node_id
HAVING count(*) > 1;

-- Removed before turning around, so that `edges_connected` holds throughout.
UPDATE edges SET deleted_at = clock_timestamp()
WHERE id IN (
    SELECT edge_id FROM live_claims JOIN collisions USING (skill_id, relation, node_id)
);

UPDATE edges SET source_id = target_id, target_id = source_id
WHERE id IN (SELECT id FROM reversed_edges);

-- A live mapping takes the place of the connections it collides with. Its proof comes first;
-- without one it takes their note.
INSERT INTO edges
    (source_id, target_id, relation, note, start_date, end_date, created_at, deleted_at)
SELECT
    mapping.skill_id, mapping.node_id, mapping.relation,
    coalesce(mapping.proof, collisions.note),
    mapping.start_date, mapping.end_date, mapping.created_at, mapping.deleted_at
FROM skill_mappings AS mapping
LEFT JOIN collisions
    ON mapping.deleted_at IS NULL
    AND collisions.skill_id = mapping.skill_id
    AND collisions.relation = mapping.relation
    AND collisions.node_id = mapping.node_id;

-- Two connections that collide without a mapping become one that has the values of both.
INSERT INTO edges (source_id, target_id, relation, note, start_date, end_date, created_at)
SELECT skill_id, node_id, relation, note, start_date, end_date, created_at
FROM collisions
WHERE NOT has_mapping;

DROP TABLE skill_mappings;
