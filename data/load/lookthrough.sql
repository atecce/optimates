-- Funds looked through: each fund's latest N-PORT report (fund_report,
-- fund_holding), its shares of equity, debt and US holdings, and for the
-- stocks matched to listings (by ticker or ISIN, security_isin) the
-- money-weighted percentile of size, book-to-market and return on equity
-- among the market view's companies of the last 30 days.
--
--     psql -At -v funds=VTI,XLV -f lookthrough.sql

with latest as (select distinct on (c.ticker) c.ticker fund, r.accession, r.report_date, r.net_assets
    from fund_class c join fund_report r using (series_id) where c.ticker = any(string_to_array(:'funds', ',')) order by c.ticker, r.report_date desc),
mk as (select distinct on (ticker) ticker, market_cap, book, return_on_equity from market where date >= current_date - 30 and market_cap > 0 order by ticker, date desc),
pct as (select ticker, percent_rank() over (order by market_cap) size_p,
               percent_rank() over (order by book / market_cap) bm_p,
               percent_rank() over (order by return_on_equity) prof_p from mk where book > 0 and return_on_equity is not null),
h as (select l.fund, l.report_date, h.asset_category, h.country, h.value_usd, p.size_p, p.bm_p, p.prof_p
    from latest l join fund_holding h using (accession) left join security_isin si on si.isin = h.isin left join pct p on p.ticker = upper(coalesce(h.ticker, si.ticker)))
select fund, report_date,
  (100*sum(value_usd) filter (where asset_category = 'EC') / nullif(sum(value_usd),0))::numeric(5,0) equity_pct,
  (100*sum(value_usd) filter (where asset_category like 'DBT%' or asset_category in ('ABS-MBS','STIV')) / nullif(sum(value_usd),0))::numeric(5,0) debt_pct,
  (100*sum(value_usd) filter (where size_p is not null) / nullif(sum(value_usd) filter (where asset_category='EC'),0))::numeric(5,0) matched_pct,
  (100*sum(value_usd*size_p)/nullif(sum(value_usd) filter (where size_p is not null),0))::numeric(4,0) size,
  (100*sum(value_usd*bm_p)/nullif(sum(value_usd) filter (where size_p is not null),0))::numeric(4,0) value,
  (100*sum(value_usd*prof_p)/nullif(sum(value_usd) filter (where size_p is not null),0))::numeric(4,0) profit,
  (100*sum(value_usd) filter (where country = 'US') / nullif(sum(value_usd),0))::numeric(5,0) us_pct
from h group by 1,2 order by 1;
