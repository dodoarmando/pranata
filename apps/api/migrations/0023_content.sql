-- Workflow content (D-23, D-25): the seven kinds share content_items, and each
-- kind keeps its own fields in a detail table keyed by the item id. New
-- tables, invisible to release N-1 (D-50). Items may be deleted (D-31), so the
-- app role keeps DELETE; detail rows and redirects go with their item.
CREATE TABLE content_items (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    kind text NOT NULL CHECK (kind IN (
        'news_post', 'announcement', 'event', 'page', 'album',
        'important_contact', 'transparency_document'
    )),
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 150),
    -- Fixed on the first publish and kept across unpublishing (D-25).
    slug text CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND char_length(slug) <= 80),
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'submitted', 'published')),
    author_id uuid NOT NULL REFERENCES users (id),
    submitted_at timestamptz,
    first_published_at timestamptz,
    -- When the current publication started; null while not Published.
    published_at timestamptz,
    search_text text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (status <> 'published' OR (published_at IS NOT NULL AND first_published_at IS NOT NULL))
);

-- One Slug namespace per kind.
CREATE UNIQUE INDEX content_items_slug ON content_items (kind, slug) WHERE slug IS NOT NULL;
CREATE INDEX content_items_listing ON content_items (kind, status, published_at DESC);

-- Old Slugs of an item, each still answering with a redirect to its current one.
CREATE TABLE slug_redirects (
    kind text NOT NULL,
    slug text NOT NULL,
    item_id uuid NOT NULL REFERENCES content_items (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (kind, slug)
);

CREATE INDEX slug_redirects_item ON slug_redirects (item_id);

-- A Category in use cannot be deleted (D-28): RESTRICT answers 409 category_in_use.
CREATE TABLE news_posts (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    category_id uuid NOT NULL REFERENCES categories (id) ON DELETE RESTRICT,
    body jsonb NOT NULL,
    cover_asset_id uuid REFERENCES media_assets (id),
    cover_caption text CHECK (char_length(cover_caption) <= 200)
);

CREATE INDEX news_posts_category ON news_posts (category_id);
