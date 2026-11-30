-- Valuation models' market values (the valuation crate; store-valuation
-- writes them): each listing at each month-end, valued out of sample (by a
-- model fitted on the other companies that date), in its listing's
-- currency. And each model's scores, at each month-end and over all of
-- them (MODELS.md, "How to judge them").

CREATE TABLE valuation_model (
    name        text PRIMARY KEY,
    description text NOT NULL,
    position    integer NOT NULL       -- the order a menu lists them
);

CREATE TABLE model_value (
    model  text NOT NULL REFERENCES valuation_model (name),
    ticker text NOT NULL REFERENCES listing (ticker),
    date   date NOT NULL,
    value  double precision NOT NULL,
    PRIMARY KEY (model, ticker, date)
);
CREATE INDEX model_value_ticker_idx ON model_value (ticker, date);

CREATE TABLE model_score (
    model     text NOT NULL REFERENCES valuation_model (name),
    date      date,                     -- null: over every month-end
    n         integer NOT NULL,
    typical   double precision NOT NULL, -- the median factor off
    bias      double precision NOT NULL, -- median log(market / model)
    within_15 double precision NOT NULL,
    within_25 double precision NOT NULL,
    r2        double precision NOT NULL  -- of log price-to-book
);
CREATE UNIQUE INDEX model_score_idx ON model_score (model, coalesce(date, '0001-01-01'));
