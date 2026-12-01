-- The Village's internal region tree: Hamlets, optional RWs and RTs (D-21).
-- A new table, invisible to release N-1 (D-50). The app role keeps DELETE: a
-- unit that nothing uses may be deleted.
CREATE TABLE region_units (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    level text NOT NULL CHECK (level IN ('hamlet', 'rw', 'rt')),
    parent_id uuid REFERENCES region_units (id),
    -- Hamlets only; without the Hamlet term ("I Cikadu", not "Dusun I Cikadu").
    name text,
    -- RWs and RTs only.
    number smallint CHECK (number BETWEEN 1 AND 999),
    position integer NOT NULL DEFAULT 0,
    is_active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT region_units_shape CHECK (
        (level = 'hamlet'
            AND name IS NOT NULL AND number IS NULL AND parent_id IS NULL)
        OR (level IN ('rw', 'rt')
            AND name IS NULL AND number IS NOT NULL AND parent_id IS NOT NULL)
    )
);

CREATE UNIQUE INDEX region_units_hamlet_name_key
    ON region_units (lower(name)) WHERE level = 'hamlet';
-- RWs are numbered across the Village.
CREATE UNIQUE INDEX region_units_rw_number_key
    ON region_units (number) WHERE level = 'rw';
CREATE UNIQUE INDEX region_units_rt_number_key
    ON region_units (parent_id, number) WHERE level = 'rt';
CREATE INDEX region_units_parent_idx ON region_units (parent_id);
