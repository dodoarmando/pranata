-- Sudo failures get their own counter (D-34): ten wrong sign-in passwords no
-- longer stop a signed-in Administrator from confirming Sudo Mode, and ten
-- wrong Sudo passwords no longer lock sign-in.
--
-- Expand only (D-50). Release N-1 inserts without `kind`, so its rows take the
-- default and count as sign-in failures; it keeps counting both kinds together.
ALTER TABLE login_failures
    ADD COLUMN kind text NOT NULL DEFAULT 'sign_in'
    CHECK (kind IN ('sign_in', 'sudo'));

CREATE INDEX login_failures_username_kind_at_idx ON login_failures (username, kind, at);
