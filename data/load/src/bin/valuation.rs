//! Every valuation model (the valuation crate) at every month-end: each
//! listing valued out of sample by models fitted on the other companies
//! that date, written to Postgres (model_value), with each model's scores
//! (model_score), and the comparison printed.
//!
//!     load-valuation [PUBLISHED]
//!
//! With PUBLISHED (a path), the last month-end's fit is also written there
//! as JSON (valuation::Published: every model fitted on that day's whole
//! cross-section), for the apps to value the companies they keep
//! (derived.sh uploads it beside the breakpoints).
//!
//! The panel at a month-end, point in time: each listing's market cap,
//! price-to-book (so book value), trailing earnings and return on equity,
//! and Ohlson's inputs from the market table that day, in its listing's
//! currency; its leverage (debt over debt plus equity) and R&D over book
//! from the latest reports filed by that day, each a ratio of the
//! company's own statements, so currency-free. Companies with book value
//! at or below zero are left out (price-to-book means nothing there).

use std::collections::HashMap;
use std::error::Error;

use chrono::NaiveDate;
use postgres::{Client, NoTls};
use valuation::{cross_validate, score, Company};

/// Companies a model is fitted on are the other four fifths of the date's.
const FOLDS: usize = 5;

fn main() -> Result<(), Box<dyn Error>> {
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;

    // Month-ends: the last day each month with market values.
    let dates: Vec<NaiveDate> = db.query(
        "SELECT max(date) FROM market GROUP BY date_trunc('month', date) HAVING count(*) > 100 ORDER BY 1", &[])?
        .iter().map(|r| r.get(0)).collect();
    eprintln!("{} month-ends, {} to {}", dates.len(), dates.first().unwrap(), dates.last().unwrap());

    // Each listing's market row on those days, in its own currency.
    let rows = db.query(
        "SELECT m.ticker, m.date, l.issuer_id, coalesce(left(i.sic, 2), ''), m.market_cap, m.price_to_book,
                m.earnings_yield, m.return_on_equity, m.cost_of_equity, m.persistence
         FROM market m JOIN listing l ON l.ticker = m.ticker AND l.currency = m.currency
              JOIN issuer i ON i.id = l.issuer_id
         WHERE m.date = ANY($1) AND m.price_to_book > 0 AND m.market_cap > 0", &[&dates])?;
    eprintln!("{} listing-months", rows.len());

    let facts = Facts::load(&mut db)?;
    let mut panels: HashMap<NaiveDate, Vec<Company>> = HashMap::new();
    for r in &rows {
        let (ticker, date, issuer): (String, NaiveDate, i32) = (r.get(0), r.get(1), r.get(2));
        let (market_value, pb): (f64, f64) = (r.get(4), r.get(5));
        let earnings_yield: Option<f64> = r.get(6);
        let (debt, equity, rnd) = (facts.at(issuer, "TotalDebt", date), facts.at(issuer, "StockholdersEquity", date),
                                   facts.at(issuer, "ResearchAndDevelopment", date));
        let leverage = match (debt, &equity) {
            (Some((d, cd)), Some((e, ce))) if cd == *ce && d + e > 0.0 => Some(d / (d + e)),
            _ => None,
        };
        // Three fiscal years' net income, in the statements' currency, put in the
        // market's by the ratio of book value (market terms) to equity (the
        // statements').
        let earnings_3y = match (facts.average_annual(issuer, "NetIncome", date, 3), &equity) {
            (Some((x, cx)), Some((e, ce))) if cx == *ce && *e > 0.0 => Some(x * (market_value / pb) / e),
            _ => None,
        };
        let operating_cash_flow = match (facts.average_annual(issuer, "NetCashProvidedByOperatingActivities", date, 1), &equity) {
            (Some((x, cx)), Some((e, ce))) if cx == *ce && *e > 0.0 => Some(x * (market_value / pb) / e),
            _ => None,
        };
        let rnd_to_book = match (rnd, equity) {
            (Some((x, cx)), Some((e, ce))) if cx == ce && e > 0.0 => Some(x / e),
            _ => None,
        };
        panels.entry(date).or_default().push(Company {
            ticker, industry: r.get(3), market_value, book: market_value / pb,
            earnings: earnings_yield.map(|y| y * market_value),
            earnings_3y,
            operating_cash_flow,
            leverage, rnd_to_book,
            roe: r.get(7), cost_of_equity: r.get(8), persistence: r.get(9),
        });
    }

    let models = valuation::all();
    let mut tx = db.transaction()?;
    tx.execute("DELETE FROM model_score", &[])?;
    tx.execute("DELETE FROM model_value", &[])?;
    tx.execute("DELETE FROM valuation_model", &[])?;
    for (i, m) in models.iter().enumerate() {
        tx.execute("INSERT INTO valuation_model (name, description, position) VALUES ($1, $2, $3)",
            &[&m.name(), &m.description(), &(i as i32)])?;
    }
    // Every (market, model, book) by model, over all month-ends.
    let mut pooled: Vec<Vec<(f64, f64, f64)>> = vec![Vec::new(); models.len()];
    let mut latest: Vec<Option<valuation::Score>> = vec![None; models.len()];
    let last = *dates.last().unwrap();
    for date in &dates {
        let Some(companies) = panels.get(date) else { continue };
        let values = cross_validate(&models, companies, FOLDS);
        for (k, m) in models.iter().enumerate() {
            let (mut tickers, mut vals, mut rows) = (Vec::new(), Vec::new(), Vec::new());
            for (c, v) in companies.iter().zip(&values[k]) {
                if let Some(v) = v {
                    tickers.push(c.ticker.clone());
                    vals.push(*v);
                    rows.push((c.market_value, *v, c.book));
                }
            }
            tx.execute("INSERT INTO model_value (model, ticker, date, value)
                        SELECT $1, t, $2, v FROM unnest($3::text[], $4::float8[]) AS x(t, v)",
                &[&m.name(), date, &tickers, &vals])?;
            if let Some(s) = score(&rows) {
                write_score(&mut tx, m.name(), Some(*date), &s)?;
                if *date == last { latest[k] = Some(s) }
            }
            pooled[k].extend(rows);
        }
    }
    println!("{:<12} {:>9} {:>9} {:>7} {:>7} {:>7}   latest month: {:>8} {:>7}", "model", "values", "typical", "bias", "≤25%", "R²", "typical", "R²");
    for (k, m) in models.iter().enumerate() {
        let Some(s) = score(&pooled[k]) else { continue };
        write_score(&mut tx, m.name(), None, &s)?;
        let l = latest[k];
        println!("{:<12} {:>9} {:>8.2}× {:>+7.2} {:>6.0}% {:>7.2}   {:>21} {:>7}", m.name(), s.n, s.typical, s.bias, 100.0 * s.within_25, s.r2,
            l.map(|l| format!("{:.2}×", l.typical)).unwrap_or_default(), l.map(|l| format!("{:.2}", l.r2)).unwrap_or_default());
    }
    tx.commit()?;
    if let (Some(path), Some(companies)) = (std::env::args().nth(1), panels.get(&last)) {
        let published = valuation::publish(&models, companies, &last.to_string());
        if let Some(dir) = std::path::Path::new(&path).parent() { std::fs::create_dir_all(dir)? }
        std::fs::write(&path, serde_json::to_vec(&published)?)?;
        eprintln!("published {} models fitted on {} companies at {} to {}", published.models.len(), companies.len(), last, path);
    }
    Ok(())
}

fn write_score(tx: &mut postgres::Transaction, model: &str, date: Option<NaiveDate>, s: &valuation::Score) -> Result<(), Box<dyn Error>> {
    tx.execute("INSERT INTO model_score (model, date, n, typical, bias, within_15, within_25, r2) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        &[&model, &date, &(s.n as i32), &s.typical, &s.bias, &s.within_15, &s.within_25, &s.r2])?;
    Ok(())
}

/// The reported values the models use, by issuer and item: (filed, period
/// end, value, currency), so a date sees only what was filed by then.
struct Facts(HashMap<(i32, String), Vec<(NaiveDate, NaiveDate, f64, String)>>);

impl Facts {
    fn load(db: &mut Client) -> Result<Facts, Box<dyn Error>> {
        let rows = db.query(
            "SELECT f.issuer_id, f.item, g.filed_at, f.period_end, f.value, f.currency::text
             FROM fact f JOIN filing g USING (accession)
             WHERE NOT f.derived AND ((f.item IN ('TotalDebt', 'StockholdersEquity') AND f.period = 'pit')
                                      OR (f.item IN ('ResearchAndDevelopment', 'NetIncome', 'NetCashProvidedByOperatingActivities') AND f.period = '12m'))", &[])?;
        let mut map: HashMap<(i32, String), Vec<(NaiveDate, NaiveDate, f64, String)>> = HashMap::new();
        for r in rows {
            map.entry((r.get(0), r.get(1))).or_default().push((r.get(2), r.get(3), r.get(4), r.get::<_, String>(5).trim().to_string()));
        }
        Ok(Facts(map))
    }

    /// The mean of the last `years` fiscal years' values reported by `date`
    /// (period ends at least 300 days apart, each as first reported), in
    /// their currency; None with fewer years.
    fn average_annual(&self, issuer: i32, item: &str, date: NaiveDate, years: usize) -> Option<(f64, String)> {
        let list = self.0.get(&(issuer, item.to_string()))?;
        let mut known: Vec<&(NaiveDate, NaiveDate, f64, String)> = list.iter().filter(|(filed, ..)| *filed <= date).collect();
        // Latest period first; within a period, the first filing of it.
        known.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut picked: Vec<&(NaiveDate, NaiveDate, f64, String)> = Vec::new();
        for k in known {
            if picked.last().is_none_or(|p| (p.1 - k.1).num_days() >= 300 && p.3 == k.3) {
                picked.push(k);
                if picked.len() == years { break }
            }
        }
        (picked.len() == years).then(|| (picked.iter().map(|p| p.2).sum::<f64>() / years as f64, picked[0].3.clone()))
    }

    /// The value for the latest period reported in a filing made by `date`
    /// (the first filing of it), with its currency.
    fn at(&self, issuer: i32, item: &str, date: NaiveDate) -> Option<(f64, String)> {
        let list = self.0.get(&(issuer, item.to_string()))?;
        list.iter().filter(|(filed, ..)| *filed <= date)
            .max_by(|a, b| (a.1, std::cmp::Reverse(a.0)).cmp(&(b.1, std::cmp::Reverse(b.0))))
            .map(|(_, _, v, c)| (*v, c.clone()))
    }
}
