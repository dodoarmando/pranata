-- The failure counters are per kind (0033): every per-username query on
-- `login_failures` filters by `kind` and uses
-- `login_failures_username_kind_at_idx`, so the index of 0011 that ignores
-- `kind` only costs every insert and delete.
--
-- Safe to drop for release N-1 (D-50): every per-username query of v0.6.0
-- filters by `kind` too. Its cleanup of old rows filters by `at` alone, which
-- neither index leads with.
DROP INDEX IF EXISTS login_failures_username_at_idx;
