-- The Residents an entry concerns, so that one person's history can be found
-- (D-69, D-94). The default lets release N-1 insert.
ALTER TABLE audit_entries ADD COLUMN resident_ids uuid[] NOT NULL DEFAULT '{}';
CREATE INDEX audit_entries_residents_idx ON audit_entries USING gin (resident_ids);
