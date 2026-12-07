-- Stooq's daily prices, adjusted for splits and dividends (total returns),
-- for the companies of interest (load-stooq --days): where Tiingo's budget
-- doesn't reach, and back before its history (BRK-A from 1980).

CREATE TABLE stooq_day (
    symbol text NOT NULL,
    date   date NOT NULL,
    close  double precision NOT NULL,  -- adjusted
    volume double precision NOT NULL,  -- adjusted
    PRIMARY KEY (symbol, date)
);
