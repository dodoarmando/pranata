-- The Village government: Positions, Officials and the Tenures that join them
-- (D-21, D-22). New tables, invisible to release N-1 (D-50). Task 10 adds the
-- Tenure rules; the grants are set once, here.
CREATE TABLE positions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    kind text NOT NULL CHECK (kind IN ('village_head', 'hamlet_head', 'other')),
    -- Null for a Hamlet head: its title follows the Hamlet and the Hamlet term.
    name text CHECK (name IS NULL OR char_length(btrim(name)) BETWEEN 1 AND 100),
    hamlet_id uuid REFERENCES region_units (id),
    position integer NOT NULL DEFAULT 0,
    is_active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT positions_hamlet_shape CHECK ((kind = 'hamlet_head') = (hamlet_id IS NOT NULL)),
    CONSTRAINT positions_name_shape CHECK ((kind = 'hamlet_head') = (name IS NULL))
);

CREATE UNIQUE INDEX positions_hamlet_head_key
    ON positions (hamlet_id) WHERE kind = 'hamlet_head';
CREATE UNIQUE INDEX positions_village_head_key
    ON positions (kind) WHERE kind = 'village_head';
CREATE UNIQUE INDEX positions_name_key
    ON positions (lower(name)) WHERE name IS NOT NULL;

-- The built-in Position. Its name is editable: some regions use another title.
INSERT INTO positions (kind, name, position) VALUES ('village_head', 'Kepala Desa', 0);

CREATE TABLE officials (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    nipd text CHECK (char_length(nipd) <= 30),
    photo_asset_id uuid REFERENCES media_assets (id),
    is_active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE tenures (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    position_id uuid NOT NULL REFERENCES positions (id),
    official_id uuid NOT NULL REFERENCES officials (id),
    kind text NOT NULL CHECK (kind IN ('definitive', 'appointee', 'acting')),
    starts_on date NOT NULL,
    ends_on date,
    decree_number text CHECK (char_length(decree_number) <= 100),
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (ends_on IS NULL OR ends_on >= starts_on)
);

-- D-22: a Position has at most one active Tenure.
CREATE UNIQUE INDEX tenures_one_active_per_position
    ON tenures (position_id) WHERE ends_on IS NULL;
CREATE INDEX tenures_official_idx ON tenures (official_id);

-- D-21: never deleted once in use.
REVOKE DELETE, TRUNCATE ON positions, officials, tenures FROM pranata_app;
