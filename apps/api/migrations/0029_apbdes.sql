-- The APBDes Summary (D-27): the budget of a fiscal year as versions (number 1
-- the initial APBDes, later numbers amendments) and cumulative realisations
-- per semester, all in whole rupiah. Live when saved, no workflow. New
-- tables, invisible to release N-1 (D-50).
CREATE TABLE apbdes_versions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    fiscal_year smallint NOT NULL CHECK (fiscal_year BETWEEN 2000 AND 2100),
    number smallint NOT NULL CHECK (number >= 1),
    adopted_on date NOT NULL,
    income_pad bigint NOT NULL DEFAULT 0 CHECK (income_pad BETWEEN 0 AND 1000000000000000),
    income_dana_desa bigint NOT NULL DEFAULT 0 CHECK (income_dana_desa BETWEEN 0 AND 1000000000000000),
    income_tax_share bigint NOT NULL DEFAULT 0 CHECK (income_tax_share BETWEEN 0 AND 1000000000000000),
    income_add bigint NOT NULL DEFAULT 0 CHECK (income_add BETWEEN 0 AND 1000000000000000),
    income_province_aid bigint NOT NULL DEFAULT 0 CHECK (income_province_aid BETWEEN 0 AND 1000000000000000),
    income_regency_aid bigint NOT NULL DEFAULT 0 CHECK (income_regency_aid BETWEEN 0 AND 1000000000000000),
    income_other bigint NOT NULL DEFAULT 0 CHECK (income_other BETWEEN 0 AND 1000000000000000),
    spending_governance bigint NOT NULL DEFAULT 0 CHECK (spending_governance BETWEEN 0 AND 1000000000000000),
    spending_development bigint NOT NULL DEFAULT 0 CHECK (spending_development BETWEEN 0 AND 1000000000000000),
    spending_community bigint NOT NULL DEFAULT 0 CHECK (spending_community BETWEEN 0 AND 1000000000000000),
    spending_empowerment bigint NOT NULL DEFAULT 0 CHECK (spending_empowerment BETWEEN 0 AND 1000000000000000),
    spending_emergency bigint NOT NULL DEFAULT 0 CHECK (spending_emergency BETWEEN 0 AND 1000000000000000),
    financing_receipts bigint NOT NULL DEFAULT 0 CHECK (financing_receipts BETWEEN 0 AND 1000000000000000),
    financing_expenditures bigint NOT NULL DEFAULT 0 CHECK (financing_expenditures BETWEEN 0 AND 1000000000000000),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (fiscal_year, number)
);

-- Cumulative: Semester I up to 30 June, Semester II up to 31 December.
CREATE TABLE apbdes_realisations (
    fiscal_year smallint NOT NULL CHECK (fiscal_year BETWEEN 2000 AND 2100),
    semester smallint NOT NULL CHECK (semester IN (1, 2)),
    income_pad bigint NOT NULL DEFAULT 0 CHECK (income_pad BETWEEN 0 AND 1000000000000000),
    income_dana_desa bigint NOT NULL DEFAULT 0 CHECK (income_dana_desa BETWEEN 0 AND 1000000000000000),
    income_tax_share bigint NOT NULL DEFAULT 0 CHECK (income_tax_share BETWEEN 0 AND 1000000000000000),
    income_add bigint NOT NULL DEFAULT 0 CHECK (income_add BETWEEN 0 AND 1000000000000000),
    income_province_aid bigint NOT NULL DEFAULT 0 CHECK (income_province_aid BETWEEN 0 AND 1000000000000000),
    income_regency_aid bigint NOT NULL DEFAULT 0 CHECK (income_regency_aid BETWEEN 0 AND 1000000000000000),
    income_other bigint NOT NULL DEFAULT 0 CHECK (income_other BETWEEN 0 AND 1000000000000000),
    spending_governance bigint NOT NULL DEFAULT 0 CHECK (spending_governance BETWEEN 0 AND 1000000000000000),
    spending_development bigint NOT NULL DEFAULT 0 CHECK (spending_development BETWEEN 0 AND 1000000000000000),
    spending_community bigint NOT NULL DEFAULT 0 CHECK (spending_community BETWEEN 0 AND 1000000000000000),
    spending_empowerment bigint NOT NULL DEFAULT 0 CHECK (spending_empowerment BETWEEN 0 AND 1000000000000000),
    spending_emergency bigint NOT NULL DEFAULT 0 CHECK (spending_emergency BETWEEN 0 AND 1000000000000000),
    financing_receipts bigint NOT NULL DEFAULT 0 CHECK (financing_receipts BETWEEN 0 AND 1000000000000000),
    financing_expenditures bigint NOT NULL DEFAULT 0 CHECK (financing_expenditures BETWEEN 0 AND 1000000000000000),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (fiscal_year, semester)
);
