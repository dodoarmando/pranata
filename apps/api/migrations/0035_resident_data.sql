-- Population data (D-65, D-67). Only expands, so release 0.10.0 keeps running
-- on this schema (D-50): it ignores the Permission names it does not know.

-- What this database holds and whether its Baseline is locked. The row appears
-- with the first write; R2-C adds the columns of the Baseline itself.
CREATE TABLE population_state (
    id smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    mode text NOT NULL CHECK (mode IN ('demo', 'real')),
    locked_at timestamptz
);
-- The row is the only record of demo or real and of the lock. UPDATE stays:
-- the lock sets `locked_at`, and `FOR SHARE` needs it.
REVOKE DELETE, TRUNCATE ON population_state FROM pranata_app;
ALTER TABLE role_permissions DROP CONSTRAINT role_permissions_permission_check;
ALTER TABLE role_permissions ADD CONSTRAINT role_permissions_permission_check CHECK (permission IN (
    'village.manage', 'content.write', 'content.publish', 'budget.manage', 'audit.read',
    'user.manage', 'role.manage', 'resident.read', 'resident.sensitive', 'resident.write'));
