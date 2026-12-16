-- Operating metrics companies report in prose (lib's equities::metrics):
-- read from their 8-Ks' press releases and letters (EX-99), each with the
-- sentence as evidence. One row per filing, metric and period.

CREATE TABLE company_metric (
    accession text NOT NULL,
    cik       bigint NOT NULL,
    ticker    text NOT NULL,
    filed     date NOT NULL,
    metric    text NOT NULL,           -- "long_term_stay_share"
    period    text NOT NULL,           -- as written: "Q1 2024"
    value     double precision NOT NULL,
    sentence  text NOT NULL,
    PRIMARY KEY (accession, metric, period)
);
CREATE INDEX company_metric_ticker_idx ON company_metric (ticker, metric);
