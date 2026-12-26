-- NULL marks a passage saved before bodies were split; `noera setup` splits those.
ALTER TABLE chunks ADD COLUMN heading_path text[];
