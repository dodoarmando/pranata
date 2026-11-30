-- The Setup Wizard now creates the Village with the app role (D-02), so the
-- app role may INSERT. DELETE and TRUNCATE stay revoked: the Village is never
-- removed.
GRANT INSERT ON village TO pranata_app;

-- The Setup Wizard's two choices. Both have defaults, so release N-1's
-- `village init`, which inserts without them, keeps working (D-50).
ALTER TABLE village
    ADD COLUMN hamlet_term text NOT NULL DEFAULT 'Dusun'
        CHECK (char_length(btrim(hamlet_term)) BETWEEN 1 AND 20),
    ADD COLUMN region_has_rw boolean NOT NULL DEFAULT true;
