-- Which RTs were checked on paper (D-77). A new table, invisible to release
-- N-1 (D-50).
CREATE TABLE rt_checks (
    rt_id uuid PRIMARY KEY REFERENCES region_units (id) ON DELETE CASCADE,
    checked_at timestamptz NOT NULL,
    checked_by uuid NOT NULL REFERENCES users (id),
    changed_at timestamptz          -- the last change of its Families after the tick
);
