-- Funds' portfolios from N-PORT (edgar::funds; store-funds writes them):
-- a fund is a series (S000004310, iShares Core S&P 500), its classes are
-- listings (IVV). One report per series and report date, the latest
-- filing where an amendment repeats one, and every holding on it.

CREATE TABLE fund_report (
    accession   text PRIMARY KEY,
    series_id   text NOT NULL,
    report_date date NOT NULL,
    net_assets  double precision NOT NULL,
    UNIQUE (series_id, report_date)
);

-- The fund's tickers (its share classes), from SEC's company_tickers_mf.
CREATE TABLE fund_class (
    ticker    text PRIMARY KEY,
    cik       bigint NOT NULL,
    series_id text NOT NULL,
    class_id  text NOT NULL
);
CREATE INDEX fund_class_series_idx ON fund_class (series_id);

CREATE TABLE fund_holding (
    accession      text NOT NULL REFERENCES fund_report (accession) ON DELETE CASCADE,
    position       integer NOT NULL,          -- its order in the report
    issuer         text NOT NULL,
    title          text,
    cusip          text,
    isin           text,
    ticker         text,
    value_usd      double precision NOT NULL,
    percent        double precision NOT NULL,  -- of net assets; negative for shorts
    asset_category text,                       -- EC, DBT, ABS-MBS, STIV, ...
    issuer_type    text,                       -- CORP, UST, USGSE, RF, ...
    country        text,
    maturity       date,                       -- debt
    coupon_type    text,                       -- Fixed, Floating, ...
    coupon         double precision,           -- percent a year
    PRIMARY KEY (accession, position)
);
CREATE INDEX fund_holding_isin_idx ON fund_holding (isin);
CREATE INDEX fund_holding_ticker_idx ON fund_holding (ticker);
