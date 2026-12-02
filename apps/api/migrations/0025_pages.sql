-- Pages (D-23, D-25): undated content under one of four fixed public menus,
-- always addressed at /halaman/{slug} whatever the menu. New table, invisible
-- to release N-1 (D-50). menu_position orders a Page within its menu.
CREATE TABLE pages (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    parent_menu text NOT NULL CHECK (parent_menu IN (
        'profile', 'government', 'village_data', 'information'
    )),
    body jsonb NOT NULL,
    menu_position integer NOT NULL DEFAULT 0
);

CREATE INDEX pages_menu ON pages (parent_menu, menu_position);
