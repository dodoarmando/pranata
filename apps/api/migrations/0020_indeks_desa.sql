-- The ministry's village index, one edition per data-collection year, on the
-- IDM scale (before 2024) or the Indeks Desa scale (from 2024). Scores are
-- integers in score units, 0 to 10 000 on both scales. New tables, invisible
-- to release N-1 (D-50). Not on D-21's list: a mistyped year may be deleted.
CREATE TABLE indeks_desa_editions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    year smallint NOT NULL UNIQUE CHECK (year BETWEEN 2015 AND 2100),
    scale text NOT NULL CHECK (scale IN ('idm', 'indeks_desa')),
    score_units integer NOT NULL CHECK (score_units BETWEEN 0 AND 10000),
    status text NOT NULL CHECK (
        status IN ('very_underdeveloped', 'underdeveloped', 'developing', 'advanced', 'independent')
    ),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((year < 2024) = (scale = 'idm'))
);

CREATE TABLE indeks_desa_dimensions (
    edition_id uuid NOT NULL REFERENCES indeks_desa_editions (id) ON DELETE CASCADE,
    dimension text NOT NULL CHECK (
        dimension IN (
            'social_resilience', 'economic_resilience', 'environmental_resilience',
            'basic_services', 'social', 'economy', 'environment', 'accessibility', 'governance'
        )
    ),
    score_units integer NOT NULL CHECK (score_units BETWEEN 0 AND 10000),
    PRIMARY KEY (edition_id, dimension)
);
