-- The conditional factor model (lib's backtest::ipca, load-factors): each
-- month, the model fitted on every month before (and how well it did out
-- of sample), and each company's expected excess return for the next month
-- with each characteristic's part in it. Written once a month, kept.

CREATE TABLE factor_model (
    month          date PRIMARY KEY,       -- the month-end scored
    factors        integer NOT NULL,
    months         integer NOT NULL,       -- months fitted on
    companies      integer NOT NULL,       -- companies scored
    total_r2       double precision,       -- out of sample, refitted yearly from 2017
    predictive_r2  double precision
);

CREATE TABLE factor_expectation (
    month     date NOT NULL,
    ticker    text NOT NULL,
    expected  double precision NOT NULL,   -- next month's excess return, a fraction
    PRIMARY KEY (month, ticker)
);

CREATE TABLE factor_contribution (
    month           date NOT NULL,
    ticker          text NOT NULL,
    characteristic  text NOT NULL,         -- load's factors::NAMES, or "the market"
    rank            double precision NOT NULL,  -- its rank that month, -0.5 to 0.5
    contribution    double precision NOT NULL,  -- its part of the expected return
    PRIMARY KEY (month, ticker, characteristic)
);
