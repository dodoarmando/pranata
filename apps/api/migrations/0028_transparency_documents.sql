-- Transparency Documents (D-23, D-38, D-39): workflow items with no Slug and
-- no detail page. The content item's title holds the document title; the PDF
-- is a document Media Asset, publicly served only while a Published document
-- references it. New table, invisible to release N-1 (D-50).
CREATE TABLE transparency_documents (
    item_id uuid PRIMARY KEY REFERENCES content_items (id) ON DELETE CASCADE,
    document_type text NOT NULL CHECK (document_type IN (
        'apbdes', 'apbdes_amendment', 'realisation_report', 'rkpdes', 'rpjmdes',
        'village_regulation', 'other')),
    fiscal_year smallint NOT NULL CHECK (fiscal_year BETWEEN 2000 AND 2100),
    description text CHECK (char_length(description) <= 300),
    file_asset_id uuid NOT NULL REFERENCES media_assets (id)
);

CREATE INDEX transparency_documents_file ON transparency_documents (file_asset_id);
CREATE INDEX transparency_documents_year ON transparency_documents (fiscal_year);
