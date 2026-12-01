-- The Village's vision, missions and RPJMDes period (D-03). Every column is
-- nullable or has a default, so release N-1 keeps working on this schema (D-50).
ALTER TABLE village
    ADD COLUMN vision text,
    -- Ordered list of mission statements.
    ADD COLUMN missions jsonb NOT NULL DEFAULT '[]',
    ADD COLUMN rpjmdes_start smallint,
    ADD COLUMN rpjmdes_end smallint,
    ADD CONSTRAINT village_rpjmdes_period CHECK (
        (rpjmdes_start IS NULL AND rpjmdes_end IS NULL)
        OR (rpjmdes_start BETWEEN 2000 AND 2100
            AND rpjmdes_end BETWEEN rpjmdes_start AND 2100)
    );
