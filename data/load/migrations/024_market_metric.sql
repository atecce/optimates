-- Measures companies report by market (lib's equities::metrics): an
-- apartment REIT's units and average monthly rent for each metro, from its
-- quarterly releases (8-K EX-99), one row per filing, market and measure.
-- Many sources for one metro's rent corroborate each other.

CREATE TABLE market_metric (
    accession text NOT NULL,
    cik       bigint NOT NULL,
    ticker    text NOT NULL,
    filed     date NOT NULL,
    period    text NOT NULL,           -- "Q2 2026"
    market    text NOT NULL,           -- as the company names it: "Dallas/Austin"
    metric    text NOT NULL,           -- "average_rent", "units"
    value     double precision NOT NULL,
    PRIMARY KEY (accession, market, metric)
);
CREATE INDEX market_metric_market_idx ON market_metric (market, metric, period);
