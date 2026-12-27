-- NULL means saved before notes were split into passages.
ALTER TABLE chunks ADD COLUMN heading_path text[];
