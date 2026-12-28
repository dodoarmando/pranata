-- The lock of the Baseline (D-78), the months that are stored from then on
-- (D-82, D-89), and what may never be deleted again (D-92). Only expands, so
-- release 0.11.0 keeps running on this schema (D-50): it never sets
-- `locked_at`, and it fills none of the new columns.
ALTER TABLE population_state
    -- The first month that is recapped.
    ADD COLUMN first_month date CHECK (extract(day FROM first_month) = 1),
    ADD COLUMN locked_by uuid REFERENCES users (id),
    -- The first change after the lock, which ends its undo.
    ADD COLUMN first_change_at timestamptz,
    ADD CONSTRAINT population_state_lock_is_whole
        CHECK ((locked_at IS NULL) = (first_month IS NULL));

-- The Baseline is the month before the first one that is recapped.
CREATE TABLE recap_months (
    month date PRIMARY KEY CHECK (extract(day FROM month) = 1),
    state text NOT NULL CHECK (state IN ('baseline', 'closed', 'sent')),
    -- What the month counted; the Baseline has none.
    recap jsonb,
    -- The public figures, as raw counts.
    figures jsonb NOT NULL,
    stored_at timestamptz NOT NULL,
    stored_by uuid NOT NULL REFERENCES users (id),
    sent_on date,
    sent_note text,
    sent_at timestamptz,
    sent_by uuid REFERENCES users (id),
    -- A Sent month is never repaired, so it cannot be stored incomplete.
    CONSTRAINT recap_months_recap_is_there CHECK ((recap IS NULL) = (state = 'baseline')),
    CONSTRAINT recap_months_sent_is_whole
        CHECK (num_nonnulls(sent_on, sent_at, sent_by) = CASE state WHEN 'sent' THEN 3 ELSE 0 END)
);

-- Everyone a stored month counts at its end, which is what the next one opens
-- with.
CREATE TABLE recap_people (
    month date NOT NULL REFERENCES recap_months (month),
    resident_id uuid NOT NULL REFERENCES residents (id),
    family_id uuid NOT NULL REFERENCES families (id),
    hamlet_id uuid NOT NULL REFERENCES region_units (id),
    sex text NOT NULL,
    citizenship text NOT NULL,
    PRIMARY KEY (month, resident_id)
);

-- Guards look at the state of the row instead of revoking the right: before
-- the lock people are deleted freely, and a closed month can be reopened. Each
-- names its search path: a temporary table of whoever writes, with the name of
-- one of these, would otherwise be looked at instead.
CREATE FUNCTION keep_after_the_lock() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM population_state WHERE locked_at IS NOT NULL) THEN
        RAISE EXCEPTION 'nothing is deleted from % once the Baseline is locked', TG_TABLE_NAME
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN OLD;
END
$$;
CREATE TRIGGER families_kept BEFORE DELETE ON families
    FOR EACH ROW EXECUTE FUNCTION keep_after_the_lock();
CREATE TRIGGER residents_kept BEFORE DELETE ON residents
    FOR EACH ROW EXECUTE FUNCTION keep_after_the_lock();

-- For every table with a `month` that a stored month owns.
CREATE FUNCTION keep_stored_month() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    stored text := (SELECT state FROM recap_months WHERE month = OLD.month);
BEGIN
    IF stored = 'sent' OR (stored = 'baseline' AND EXISTS (
        SELECT 1 FROM population_state WHERE locked_at IS NOT NULL
    )) THEN
        RAISE EXCEPTION 'a % month never changes', stored USING ERRCODE = 'restrict_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER recap_months_kept BEFORE UPDATE OR DELETE ON recap_months
    FOR EACH ROW EXECUTE FUNCTION keep_stored_month();
CREATE TRIGGER recap_people_kept BEFORE UPDATE OR DELETE ON recap_people
    FOR EACH ROW EXECUTE FUNCTION keep_stored_month();

-- It would pass by the triggers above.
REVOKE TRUNCATE ON families, residents, recap_months, recap_people FROM pranata_app;

-- The Role the User held when they did it (D-94). Older entries, and those of
-- release 0.11.0, have none.
ALTER TABLE audit_entries ADD COLUMN actor_role text;
