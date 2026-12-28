-- How skills were used, learned or taught through other nodes. Removing a link comes later.
CREATE TABLE skill_links (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    skill_id   uuid NOT NULL REFERENCES nodes (id),
    node_id    uuid NOT NULL REFERENCES nodes (id),
    relation   text NOT NULL CHECK (relation IN ('used', 'learned', 'taught')),
    start_date text,
    end_date   text,
    proof      text CHECK (char_length(proof) <= 500),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CHECK (skill_id <> node_id)
);

CREATE UNIQUE INDEX skill_links_linked ON skill_links (skill_id, node_id, relation)
    WHERE deleted_at IS NULL;
