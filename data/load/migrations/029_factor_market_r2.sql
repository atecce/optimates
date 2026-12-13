-- The factor model's record beside the market alone's (no characteristics,
-- one factor: the constant), so what the characteristics add is the
-- difference; and how many characteristics it was fitted on (27 from
-- December 2026: the seven price-action ones left out).

ALTER TABLE factor_model ADD COLUMN market_r2 double precision;
ALTER TABLE factor_model ADD COLUMN characteristics integer;
