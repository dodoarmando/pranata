-- Partners (the logo strip of the home page) and Quick Links (the shortcuts
-- under its search box): status-less ordered lists, live when saved (D-23).
-- New tables, invisible to release N-1 (D-50).
CREATE TABLE partners (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    logo_asset_id uuid NOT NULL REFERENCES media_assets (id),
    url text CHECK (char_length(url) <= 500),
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE quick_links (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    label text NOT NULL CHECK (char_length(btrim(label)) BETWEEN 1 AND 30),
    target text NOT NULL CHECK (char_length(target) <= 200),
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);
