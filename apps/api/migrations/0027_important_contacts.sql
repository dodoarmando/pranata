-- Important Contacts (D-23, D-38, D-39): workflow items with no Slug and no
-- detail page, grouped under a Contact Category on the public site. The
-- content item's title holds the name. A Contact Category in use cannot be
-- deleted. New table, invisible to release N-1 (D-50).
CREATE TABLE important_contacts (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    contact_category_id uuid NOT NULL REFERENCES contact_categories (id) ON DELETE RESTRICT,
    phone text NOT NULL,
    description text CHECK (char_length(description) <= 200)
);

CREATE INDEX important_contacts_category ON important_contacts (contact_category_id);
