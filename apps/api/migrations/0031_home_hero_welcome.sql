-- The Home Hero and the Head's Welcome: single-record, status-less contents
-- kept on the village row and live when saved (D-23). The hero photo stays in
-- `hero_asset_id` so release N-1 keeps reading it (D-50). Every column is
-- nullable or has a default.
ALTER TABLE village
    ADD COLUMN hero_heading text CHECK (char_length(hero_heading) <= 120),
    ADD COLUMN hero_lead text CHECK (char_length(hero_lead) <= 300),
    ADD COLUMN hero_button_label text CHECK (char_length(hero_button_label) <= 30),
    ADD COLUMN hero_button_target text CHECK (char_length(hero_button_target) <= 500),
    ADD COLUMN hero_updated_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN welcome_text text CHECK (char_length(welcome_text) <= 3000),
    ADD COLUMN welcome_portrait_asset_id uuid REFERENCES media_assets (id),
    ADD COLUMN welcome_updated_at timestamptz NOT NULL DEFAULT now();
