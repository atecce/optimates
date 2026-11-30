-- Stooq's prices at each month-end, adjusted for splits and dividends
-- (total returns), for every US symbol in its bulk file (store-stooq):
-- many more than the listings with Tiingo's daily closes. A symbol is
-- matched to its EDGAR filer where the SEC's ticker map has it (current
-- tickers only).

CREATE TABLE stooq_month (
    symbol text NOT NULL,
    date   date NOT NULL,
    close  double precision NOT NULL,  -- adjusted
    volume double precision NOT NULL,  -- that day's, adjusted
    PRIMARY KEY (symbol, date)
);

CREATE TABLE stooq_symbol (
    symbol     text PRIMARY KEY,
    grp        text NOT NULL,           -- "nasdaq stocks", "nyse etfs", ...
    first_date date NOT NULL,
    last_date  date NOT NULL,
    cik        bigint                   -- its EDGAR filer, where known
);
CREATE INDEX stooq_symbol_cik_idx ON stooq_symbol (cik);
