-- When a connection held, as partial dates.
ALTER TABLE edges ADD COLUMN start_date text, ADD COLUMN end_date text;
