-- The Village's own choices (D-02): logo, colour, office contacts and hours,
-- social links, tile source and the external service URL. Every column is
-- nullable or has a default, so release N-1 keeps working on this schema (D-50).
ALTER TABLE village
    ADD COLUMN logo_asset_id uuid REFERENCES media_assets (id),
    -- Null means the product colour.
    ADD COLUMN primary_colour text CHECK (primary_colour ~ '^#[0-9a-f]{6}$'),
    ADD COLUMN office_address text,
    ADD COLUMN office_postal_code text,
    ADD COLUMN office_phone text,
    ADD COLUMN office_email text,
    ADD COLUMN office_whatsapp text,
    ADD COLUMN office_hours jsonb NOT NULL DEFAULT '[]',
    ADD COLUMN social_links jsonb NOT NULL DEFAULT '[]',
    ADD COLUMN tile_source text NOT NULL DEFAULT 'openstreetmap'
        CHECK (tile_source IN ('openstreetmap', 'esri_world_imagery')),
    ADD COLUMN service_url text,
    -- Settings have their own stale-write check, apart from the profile's.
    ADD COLUMN settings_updated_at timestamptz NOT NULL DEFAULT now();
