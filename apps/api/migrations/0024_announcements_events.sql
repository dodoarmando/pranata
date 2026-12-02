-- Announcements and Events (D-26), two more kinds on content_items. New
-- tables, invisible to release N-1 (D-50). An Announcement is shown for the
-- days starts_on to ends_on, both inclusive, in the Village's time zone; an
-- Event keeps its place in the lists when cancelled.
CREATE TABLE announcements (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    body jsonb NOT NULL,
    starts_on date NOT NULL,
    ends_on date NOT NULL,
    CHECK (ends_on >= starts_on)
);

-- Serves the public list of what is in effect.
CREATE INDEX announcements_period ON announcements (starts_on, ends_on);

-- A Category in use cannot be deleted (D-28): RESTRICT answers 409 category_in_use.
CREATE TABLE events (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    category_id uuid NOT NULL REFERENCES categories (id) ON DELETE RESTRICT,
    body jsonb NOT NULL,
    cover_asset_id uuid REFERENCES media_assets (id),
    location text NOT NULL CHECK (char_length(btrim(location)) BETWEEN 1 AND 150),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    cancelled_at timestamptz,
    cancellation_note text CHECK (char_length(cancellation_note) <= 200),
    CHECK (ends_at > starts_at)
);

CREATE INDEX events_category ON events (category_id);
CREATE INDEX events_schedule ON events (ends_at, starts_at);
