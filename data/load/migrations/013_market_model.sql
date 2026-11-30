-- The valuation model each day (equities::valuation, VALUATION.md 2): the
-- cost of equity (the 10-year Treasury yield plus the equity premium), the
-- persistence of the company's excess return as estimated from its annual
-- reports filed by then, the price-to-book Ohlson's model gives them, and the
-- market's over it, less 1.
ALTER TABLE market
    ADD COLUMN cost_of_equity     double precision,
    ADD COLUMN persistence        double precision,
    ADD COLUMN fair_price_to_book double precision,
    ADD COLUMN model_premium      double precision;
