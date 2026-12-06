-- The market table keeps what was known each day, and its ratios are
-- computed: a view of the same name and columns, as lib's
-- valuation::Market computes them (its methods), so nothing reading
-- `market` changes, and no stored ratio can go stale against its inputs.
--
--   market_day   close, market cap, and the inputs: book value, the four
--                quarters' income, their average book, the cost of equity,
--                the persistence
--   market       those, and price-to-book, return on equity, earnings
--                yield, the model's price-to-book and its premium
--
-- The inputs of the rows already stored are recovered exactly from their
-- ratios: book = market cap / price-to-book, income = earnings yield ×
-- market cap, average book = income / return on equity. Where the return
-- on equity was exactly 0 (income 0), any positive average book gives it
-- again: the book value stands in, or the market cap.

ALTER TABLE market RENAME TO market_day;
ALTER TABLE market_day RENAME CONSTRAINT market_pkey TO market_day_pkey;
ALTER TABLE market_day
    ADD COLUMN book double precision,
    ADD COLUMN income double precision,
    ADD COLUMN average_book double precision;
UPDATE market_day SET
    book = CASE WHEN price_to_book > 0 THEN market_cap / price_to_book END,
    income = earnings_yield * market_cap,
    average_book = CASE WHEN return_on_equity <> 0 THEN earnings_yield * market_cap / return_on_equity
                        WHEN return_on_equity = 0 THEN CASE WHEN price_to_book > 0 THEN market_cap / price_to_book ELSE abs(market_cap) END
                   END;
ALTER TABLE market_day
    DROP COLUMN price_to_book,
    DROP COLUMN return_on_equity,
    DROP COLUMN earnings_yield,
    DROP COLUMN fair_price_to_book,
    DROP COLUMN model_premium;

CREATE VIEW market AS
SELECT d.ticker, d.date, d.currency, d.close, d.market_cap,
       r.price_to_book, r.return_on_equity, r.earnings_yield,
       d.cost_of_equity, d.persistence,
       f.fair_price_to_book,
       r.price_to_book / f.fair_price_to_book - 1 AS model_premium,
       d.book, d.income, d.average_book
FROM market_day d,
     -- Market::price_to_book, return_on_equity, earnings_yield.
     LATERAL (SELECT CASE WHEN d.book > 0 THEN d.market_cap / d.book END AS price_to_book,
                     CASE WHEN d.average_book > 0 THEN d.income / d.average_book END AS return_on_equity,
                     d.income / d.market_cap AS earnings_yield) r,
     -- Market::fair_price_to_book: Ohlson's 1 + ω/(1 + r − ω)·(ROE − r),
     -- where ω < 1 + r, and only when positive.
     LATERAL (SELECT CASE WHEN o.v > 0 THEN o.v END AS fair_price_to_book
              FROM (SELECT CASE WHEN d.persistence < 1 + d.cost_of_equity
                                THEN 1 + d.persistence / ((1 + d.cost_of_equity) - d.persistence) * (r.return_on_equity - d.cost_of_equity)
                           END AS v) o) f;
