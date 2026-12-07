-- Public search (D-18): full text over content_items.search_text with the
-- `simple` configuration (the texts are Indonesian), accents folded by
-- unaccent, and trigram similarity on titles for typos.
--
-- Both extensions are trusted, so the database owner that runs migrations may
-- create them without being a superuser.
CREATE EXTENSION IF NOT EXISTS unaccent SCHEMA public;
CREATE EXTENSION IF NOT EXISTS pg_trgm SCHEMA public;

-- unaccent() is only STABLE, which an index expression may not call; this
-- wrapper pins the dictionary and so can be IMMUTABLE.
CREATE FUNCTION pranata_unaccent(text) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT
    AS $$ SELECT public.unaccent('public.unaccent'::regdictionary, $1) $$;

GRANT EXECUTE ON FUNCTION pranata_unaccent(text) TO pranata_app;

CREATE INDEX content_items_search ON content_items
    USING gin (to_tsvector('simple', pranata_unaccent(search_text)))
    WHERE status = 'published';

CREATE INDEX content_items_title_trgm ON content_items
    USING gin (pranata_unaccent(lower(title)) gin_trgm_ops)
    WHERE status = 'published';
