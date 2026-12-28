-- Skill links are called skill mappings.
ALTER TABLE skill_links RENAME TO skill_mappings;
ALTER TABLE skill_mappings RENAME CONSTRAINT skill_links_pkey TO skill_mappings_pkey;
ALTER TABLE skill_mappings
    RENAME CONSTRAINT skill_links_skill_id_fkey TO skill_mappings_skill_id_fkey;
ALTER TABLE skill_mappings
    RENAME CONSTRAINT skill_links_node_id_fkey TO skill_mappings_node_id_fkey;
ALTER TABLE skill_mappings
    RENAME CONSTRAINT skill_links_relation_check TO skill_mappings_relation_check;
ALTER TABLE skill_mappings
    RENAME CONSTRAINT skill_links_proof_check TO skill_mappings_proof_check;
ALTER TABLE skill_mappings RENAME CONSTRAINT skill_links_check TO skill_mappings_check;
ALTER INDEX skill_links_linked RENAME TO skill_mappings_mapped;
