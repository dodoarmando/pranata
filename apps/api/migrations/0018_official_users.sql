-- A User is linked to at most one Official and the reverse (D-33). The column
-- is nullable, so release N-1 keeps working on this schema (D-50).
ALTER TABLE officials ADD COLUMN user_id uuid UNIQUE REFERENCES users (id);
