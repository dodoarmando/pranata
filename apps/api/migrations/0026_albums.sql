-- Albums (D-23, D-25): a workflow item holding an ordered set of captioned
-- photos. New tables, invisible to release N-1 (D-50). Photos go with their
-- Album; an asset may sit in several Albums but once in each.
CREATE TABLE albums (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    description text CHECK (char_length(description) <= 500),
    held_on date
);

CREATE TABLE album_photos (
    album_id uuid NOT NULL REFERENCES albums (item_id) ON DELETE CASCADE,
    asset_id uuid NOT NULL REFERENCES media_assets (id),
    caption text CHECK (char_length(caption) <= 200),
    position integer NOT NULL,
    PRIMARY KEY (album_id, asset_id)
);

CREATE INDEX album_photos_order ON album_photos (album_id, position);
