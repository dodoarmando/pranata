-- The village map: office location, facts, the four borders, an uploaded
-- boundary and the Landmarks. Every new column is nullable or has a default and
-- landmarks is a new table, so release N-1 keeps working on this schema (D-50).
ALTER TABLE village
    ADD COLUMN office_latitude double precision,
    ADD COLUMN office_longitude double precision,
    ADD COLUMN area_m2 bigint CHECK (area_m2 > 0),
    ADD COLUMN elevation_m integer CHECK (elevation_m BETWEEN -100 AND 5000),
    ADD COLUMN district_office_distance_m integer CHECK (district_office_distance_m >= 0),
    ADD COLUMN border_north text CHECK (char_length(border_north) <= 200),
    ADD COLUMN border_east text CHECK (char_length(border_east) <= 200),
    ADD COLUMN border_south text CHECK (char_length(border_south) <= 200),
    ADD COLUMN border_west text CHECK (char_length(border_west) <= 200),
    -- A normalised GeoJSON Polygon or MultiPolygon.
    ADD COLUMN boundary jsonb,
    -- The map has its own stale-write check, apart from profile and settings.
    ADD COLUMN map_updated_at timestamptz NOT NULL DEFAULT now(),
    ADD CONSTRAINT village_office_location_both CHECK (
        (office_latitude IS NULL) = (office_longitude IS NULL)
    );

CREATE TABLE landmarks (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    category text NOT NULL CHECK (
        category IN ('education', 'health', 'worship', 'government', 'sport', 'market', 'tourism', 'other')
    ),
    latitude double precision NOT NULL,
    longitude double precision NOT NULL,
    position integer NOT NULL DEFAULT 0,
    is_active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- D-21: Landmarks are deactivated, never deleted.
REVOKE DELETE, TRUNCATE ON landmarks FROM pranata_app;
