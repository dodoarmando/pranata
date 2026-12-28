-- Temporary Stays (D-83), which their register, B.4, lists by year. A new table,
-- invisible to release 0.11.0 (D-50). No count of the population reads it.
CREATE TABLE temporary_stays (
    -- Chosen by the client, so that a repeated save makes one stay.
    id uuid PRIMARY KEY,
    -- The order of recording, for those who arrived on the same day.
    seq bigint GENERATED ALWAYS AS IDENTITY,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    sex text NOT NULL,
    -- Of a NIK, a passport or another document.
    identity_number text CHECK (identity_number ~ '^[A-Z0-9]{5,20}$'),
    birth_place text,
    birth_date date,
    -- As it was told on arrival, by whoever does not know the date.
    age smallint CHECK (age BETWEEN 0 AND 150),
    occupation text,
    nationality text NOT NULL,
    country_of_origin text,
    came_from text,
    purpose text,
    -- The host need not be a Resident.
    host_name text NOT NULL CHECK (char_length(host_name) BETWEEN 1 AND 100),
    host_address text,
    arrived_on date NOT NULL,
    left_on date CHECK (left_on >= arrived_on),
    notes text,
    -- Of what was first sent, to tell a repeated save from another one with its
    -- id.
    digest bytea NOT NULL,
    recorded_at timestamptz NOT NULL,
    recorded_by uuid NOT NULL REFERENCES users (id),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    voided_at timestamptz,
    voided_by uuid REFERENCES users (id),
    void_reason text,
    CONSTRAINT temporary_stays_birth_date_or_age CHECK (num_nonnulls(birth_date, age) = 1),
    CONSTRAINT temporary_stays_void_is_whole
        CHECK (num_nonnulls(voided_at, voided_by, void_reason) IN (0, 3))
);

-- Kept for good (D-92), also before the lock.
REVOKE DELETE, TRUNCATE ON temporary_stays FROM pranata_app;
