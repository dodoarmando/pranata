-- Dated changes after the lock (D-73, D-80, D-81): Population Events, Internal
-- Moves, splits and joins, each with what it changed, so that it can be voided.
-- Only expands, so release 0.11.0 keeps running on this schema (D-50): the new
-- columns of `residents` have defaults or may stay empty.

-- One order for changes and voids: the recap replays both by it.
CREATE SEQUENCE population_change_seq;

CREATE TABLE population_changes (
    -- Chosen by the client, so that a repeated save makes one change.
    id uuid PRIMARY KEY,
    seq bigint NOT NULL UNIQUE DEFAULT nextval('population_change_seq'),
    kind text NOT NULL CHECK (kind IN ('birth', 'death', 'arrival', 'departure', 'move', 'regroup')),
    happened_on date NOT NULL,
    -- Where someone died, came from or went to.
    place text CHECK (char_length(place) BETWEEN 1 AND 200),
    -- Someone was missing in the records, or should never have been there.
    record_correction boolean NOT NULL,
    -- Of what was sent, to tell a repeated save from another one with its id.
    digest bytea NOT NULL,
    recorded_at timestamptz NOT NULL,
    recorded_by uuid NOT NULL REFERENCES users (id),
    -- The stored month that counted it, by its first day.
    counted_in date,
    voided_at timestamptz,
    voided_by uuid REFERENCES users (id),
    void_reason text,
    void_seq bigint UNIQUE,
    -- The stored month that counted the void.
    void_counted_in date,
    CONSTRAINT population_changes_void_is_whole
        CHECK (num_nonnulls(voided_at, voided_by, void_reason, void_seq) IN (0, 4)
               AND (void_counted_in IS NULL OR voided_at IS NOT NULL))
);
CREATE INDEX population_changes_date_idx ON population_changes (happened_on, seq);

-- What a change did to each person: also to one who stays where they are and
-- only got another relationship, because the head went. Someone who dies or
-- leaves stays with their last Family.
CREATE TABLE population_change_residents (
    change_id uuid NOT NULL REFERENCES population_changes (id),
    resident_id uuid NOT NULL REFERENCES residents (id),
    -- NULL for someone who was never recorded before, as the other three.
    family_before uuid REFERENCES families (id),
    family_after uuid NOT NULL REFERENCES families (id),
    state_before text,
    state_after text NOT NULL,
    relationship_before text,
    relationship_after text NOT NULL,
    position_before smallint,
    -- The fields that a return wrote over, as they were. With a sex or
    -- citizenship goes its date in residents.*_corrected_on, null when it had
    -- none.
    overwritten jsonb,
    PRIMARY KEY (change_id, resident_id),
    CONSTRAINT population_change_residents_before_is_whole
        CHECK (num_nonnulls(family_before, state_before, relationship_before, position_before)
               IN (0, 4))
);
CREATE INDEX population_change_residents_resident_idx ON population_change_residents (resident_id);
CREATE INDEX population_change_residents_before_idx ON population_change_residents (family_before);
CREATE INDEX population_change_residents_after_idx ON population_change_residents (family_after);

-- The Families a change created, gave another RT or address, or used again.
CREATE TABLE population_change_families (
    change_id uuid NOT NULL REFERENCES population_changes (id),
    family_id uuid NOT NULL REFERENCES families (id),
    rt_before uuid REFERENCES region_units (id),
    rt_after uuid NOT NULL REFERENCES region_units (id),
    address_before text,
    -- Whether the change wrote the address, and what: also NULL, when the form
    -- of a Family that is used again has none.
    address_written boolean NOT NULL,
    address_after text,
    created boolean NOT NULL,
    PRIMARY KEY (change_id, family_id),
    CONSTRAINT population_change_families_created_from_nothing
        CHECK (created = (rt_before IS NULL)),
    CONSTRAINT population_change_families_address_after_is_written
        CHECK (address_written OR address_after IS NULL)
);
CREATE INDEX population_change_families_family_idx ON population_change_families (family_id);

-- Kept for good (D-92).
REVOKE DELETE, TRUNCATE
    ON population_changes, population_change_residents, population_change_families
    FROM pranata_app;

ALTER TABLE residents
    -- The Birth or Arrival that first recorded them was voided.
    ADD COLUMN entry_voided boolean NOT NULL DEFAULT false,
    -- When each was last corrected after the lock. The recap counts that from
    -- then on.
    ADD COLUMN sex_corrected_on date,
    ADD COLUMN citizenship_corrected_on date;
