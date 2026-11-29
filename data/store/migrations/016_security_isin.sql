-- What an ISIN trades as in the US (OpenFIGI, the figi crate's cache;
-- store-funds writes it): joins funds' holdings, which give ISINs, to
-- listings, which have tickers. A ticker as OpenFIGI gives it ("BRK/B").

CREATE TABLE security_isin (
    isin          text PRIMARY KEY,
    ticker        text NOT NULL,
    name          text,
    security_type text
);
CREATE INDEX security_isin_ticker_idx ON security_isin (ticker);
