-- A NULL embedding means the chunk is not embedded yet; embed_error says why the last
-- try failed.
ALTER TABLE chunks ALTER COLUMN embedding DROP NOT NULL;
ALTER TABLE chunks ADD COLUMN embed_error text;
