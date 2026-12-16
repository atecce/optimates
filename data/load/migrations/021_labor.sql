-- What companies say about their people (lib's equities::labor): the
-- headcount a 10-K states, and the median employee's pay and the CEO pay
-- ratio a proxy statement gives, each with the sentence it was read from.

CREATE TABLE labor (
    accession   text PRIMARY KEY,
    cik         bigint NOT NULL,
    ticker      text NOT NULL,
    form        text NOT NULL,           -- "10-K", "DEF 14A"
    report_date date,
    filed       date NOT NULL,
    employees   double precision,
    median_pay  double precision,        -- dollars a year
    pay_ratio   double precision,        -- the CEO's to the median's
    sentence    text NOT NULL
);
CREATE INDEX labor_cik_idx ON labor (cik, filed);
