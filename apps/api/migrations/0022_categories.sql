-- The two label lists the website content refers to: Categories (News Posts and
-- Events, with one built-in "Umum") and Contact Categories (Important
-- Contacts). New tables, invisible to release N-1 (D-50). Rows may be deleted,
-- so the app role keeps DELETE; later tables reference them ON DELETE RESTRICT,
-- which is what stops deleting a label that is still in use.
CREATE TABLE categories (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 40),
    is_builtin boolean NOT NULL DEFAULT false,
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX categories_name_key ON categories (lower(name));
-- Exactly one built-in Category may exist.
CREATE UNIQUE INDEX categories_one_builtin_key ON categories (is_builtin) WHERE is_builtin;

INSERT INTO categories (name, is_builtin, position) VALUES ('Umum', true, 0);

CREATE TABLE contact_categories (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 40),
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX contact_categories_name_key ON contact_categories (lower(name));
