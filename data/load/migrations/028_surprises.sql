-- The surprises load-surprises found: a company's own daily move, the
-- market taken out, far past its usual spread (load's surprises), at most
-- a budget a month. Recorded; sending is separate.

CREATE TABLE surprise_alert (
    day          date NOT NULL,
    ticker       text NOT NULL,
    day_return   double precision NOT NULL,  -- the day's, a fraction
    market_part  double precision NOT NULL,  -- its beta times the market's
    beta         double precision NOT NULL,
    surprise     double precision NOT NULL,  -- its own move in its usual spreads
    found_at     timestamptz NOT NULL DEFAULT now(),
    sent_at      timestamptz,
    PRIMARY KEY (day, ticker)
);
