-- The prints of a stored month (D-82), and stricter guards of what 0040 stores.
-- Only expands, so release 0.11.0 keeps running on this schema (D-50): it
-- neither locks nor stores a month.
CREATE TABLE recap_prints (
    month date NOT NULL REFERENCES recap_months (month),
    kind text NOT NULL CHECK (kind IN ('recap', 'mutations')),
    -- What was signed. Here and not among the files, so that a backup of the
    -- database holds the month whole.
    pdf bytea NOT NULL,
    -- Everyone on the paper, for the Audit Entry of each print (D-88).
    resident_ids uuid[] NOT NULL,
    PRIMARY KEY (month, kind)
);
REVOKE TRUNCATE ON recap_prints FROM pranata_app;

-- A Sent month, and the Baseline while it is locked. It and the guards below
-- name their search path for the reason given in 0040.
CREATE FUNCTION is_final_month(asked date) RETURNS boolean LANGUAGE sql
    SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (
        SELECT 1 FROM recap_months WHERE month = asked AND (state = 'sent' OR (
            state = 'baseline'
            AND EXISTS (SELECT 1 FROM population_state WHERE locked_at IS NOT NULL)
        ))
    )
$$;

-- For what belongs to a month: nothing goes out of a final one or comes into
-- it. OLD is null for an INSERT and NEW for a DELETE.
CREATE OR REPLACE FUNCTION keep_stored_month() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF is_final_month(OLD.month) OR is_final_month(NEW.month) THEN
        RAISE EXCEPTION 'nothing in % changes for a final month', TG_TABLE_NAME
            USING ERRCODE = 'restrict_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER recap_people_kept ON recap_people;
CREATE TRIGGER recap_people_kept BEFORE INSERT OR UPDATE OR DELETE ON recap_people
    FOR EACH ROW EXECUTE FUNCTION keep_stored_month();
CREATE TRIGGER recap_prints_kept BEFORE INSERT OR UPDATE OR DELETE ON recap_prints
    FOR EACH ROW EXECUTE FUNCTION keep_stored_month();

-- For the months themselves: one is stored as the Baseline, before the lock, or
-- as closed. A closed one can be deleted or become Sent.
CREATE FUNCTION keep_month_order() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF is_final_month(OLD.month)
        OR (TG_OP = 'INSERT' AND (NEW.state = 'sent' OR (NEW.state = 'baseline' AND EXISTS (
            SELECT 1 FROM population_state WHERE locked_at IS NOT NULL
        ))))
        OR (TG_OP = 'UPDATE' AND (NEW.month <> OLD.month OR (
            NEW.state <> OLD.state AND (OLD.state, NEW.state) <> ('closed', 'sent')
        )))
    THEN
        RAISE EXCEPTION 'a month is stored, closed and sent in this order, and then final'
            USING ERRCODE = 'restrict_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER recap_months_kept ON recap_months;
CREATE TRIGGER recap_months_kept BEFORE INSERT OR UPDATE OR DELETE ON recap_months
    FOR EACH ROW EXECUTE FUNCTION keep_month_order();

-- A change keeps the stamp of a final month, and gets none of one later: the
-- stamps tell what the month counted. While it is closed they are set and, when
-- it is reopened, cleared. No change is deleted (0041).
CREATE FUNCTION keep_stamps() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF (NEW.counted_in IS DISTINCT FROM OLD.counted_in
            AND (is_final_month(OLD.counted_in) OR is_final_month(NEW.counted_in)))
        OR (NEW.void_counted_in IS DISTINCT FROM OLD.void_counted_in
            AND (is_final_month(OLD.void_counted_in) OR is_final_month(NEW.void_counted_in)))
    THEN
        RAISE EXCEPTION 'what a final month counted never changes'
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER population_changes_stamps_kept
    BEFORE UPDATE OF counted_in, void_counted_in ON population_changes
    FOR EACH ROW EXECUTE FUNCTION keep_stamps();

-- The lock is undone only while nothing follows it (D-78). Otherwise the guards
-- above would let go of a Baseline that later figures begin with.
CREATE FUNCTION keep_the_lock() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF OLD.first_change_at IS NOT NULL
        OR EXISTS (SELECT 1 FROM recap_months WHERE state <> 'baseline')
    THEN
        RAISE EXCEPTION 'the lock stays once something was recorded or a month stored after it'
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER population_state_lock_kept BEFORE UPDATE ON population_state
    FOR EACH ROW WHEN (OLD.locked_at IS NOT NULL AND NEW.locked_at IS NULL)
    EXECUTE FUNCTION keep_the_lock();

-- Nor is it forgotten that something follows the lock, which would let the
-- undo through. The undo itself never clears a first change.
CREATE FUNCTION keep_first_change() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM population_changes)
        OR EXISTS (SELECT 1 FROM recap_months WHERE state <> 'baseline')
    THEN
        RAISE EXCEPTION 'the first change stays while a change or a later month is stored'
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER population_state_first_change_kept BEFORE UPDATE ON population_state
    FOR EACH ROW WHEN (OLD.first_change_at IS NOT NULL AND NEW.first_change_at IS NULL)
    EXECUTE FUNCTION keep_first_change();
