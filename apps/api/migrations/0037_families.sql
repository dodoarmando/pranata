-- Families and their Residents (D-63, D-72). New tables, invisible to release
-- N-1 (D-50).
--
-- No check constraint repeats the lists of the family card: a later release
-- may add a value, and this one must still run on it.
CREATE TABLE families (
    -- Chosen by the client, so that a repeated save makes one Family.
    id uuid PRIMARY KEY,
    card_number text CONSTRAINT families_card_number_key UNIQUE CHECK (card_number ~ '^[0-9]{16}$'),
    rt_id uuid NOT NULL REFERENCES region_units (id),
    address text CHECK (char_length(address) BETWEEN 1 AND 200),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- Moves with every change of a member too.
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX families_rt_idx ON families (rt_id);

CREATE TABLE residents (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    family_id uuid NOT NULL REFERENCES families (id),
    -- The order on the family card.
    position smallint NOT NULL,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'died', 'left')),
    nik text CONSTRAINT residents_nik_key UNIQUE CHECK (nik ~ '^[0-9]{16}$'),
    -- The NIK says another birth date or sex than what was typed.
    nik_mismatch boolean NOT NULL DEFAULT false,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    sex text NOT NULL,
    relationship text NOT NULL,
    birth_date date,
    birth_place text,
    citizenship text,
    religion text,
    education text,
    occupation smallint,
    marital_status text,
    reads text,
    father_name text,
    mother_name text,
    notes text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX residents_family_idx ON residents (family_id);
CREATE UNIQUE INDEX residents_one_head_idx ON residents (family_id)
    WHERE relationship = 'head' AND state = 'active';
CREATE INDEX residents_name_trgm ON residents USING gin (pranata_unaccent(lower(name)) gin_trgm_ops);
