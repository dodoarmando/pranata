-- Village bodies outside the government (BPD, LPM, PKK, BUMDes) and their
-- ordered members. New tables, invisible to release N-1 (D-50). Unlike
-- Positions and Officials they are not on D-21's list: they and their members
-- may be deleted, so the app role keeps DELETE.
CREATE TABLE institutions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 150),
    abbreviation text CHECK (char_length(abbreviation) <= 20),
    description text CHECK (char_length(description) <= 1000),
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX institutions_name_key ON institutions (lower(name));

CREATE TABLE institution_members (
    institution_id uuid NOT NULL REFERENCES institutions (id) ON DELETE CASCADE,
    position integer NOT NULL,
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    role text NOT NULL CHECK (char_length(btrim(role)) BETWEEN 1 AND 100),
    PRIMARY KEY (institution_id, position)
);
