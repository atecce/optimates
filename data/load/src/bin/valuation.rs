//! Every valuation model (the valuation crate) at every month-end: each
//! listing valued out of sample by models fitted on the other companies
//! that date, written to Postgres (model_value), with each model's scores
//! (model_score), and the comparison printed.
//!
//!     load-valuation [PUBLISHED]
//!     load-valuation --publish-only PUBLISHED
//!     load-valuation --export-features CSV
//!
//! With PUBLISHED (a path), the last month-end's fit is also written there
//! as JSON (valuation::Published: every model fitted on that day's whole
//! cross-section), for the apps to value the companies they keep
//! (derived.sh uploads it beside the breakpoints). --publish-only writes
//! only that, reading the store and writing nothing to it.
//! --export-features writes every month-end's companies, their inputs and
//! each model's out-of-fold value, as a table for other learners (Create
//! ML's trees, Rust's), reading the store and writing nothing to it.
//!
//! Each company's inputs are lib's valuation::inputs, the code the devices
//! run for the companies they keep.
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
use valuation::inputs::{company, Facts, Known, MarketDay};
use valuation::{cross_validate, score, Company};

/// Companies a model is fitted on are the other four fifths of the date's.
const FOLDS: usize = 5;

fn main() -> Result<(), Box<dyn Error>> {
    let arg = std::env::args().nth(1);
    let read_only = matches!(arg.as_deref(), Some("--publish-only" | "--export-features"));
    if !read_only {
        let mut store = load::Store::connect(&load::default_url())?;
        for m in store.migrate()? {
            eprintln!("applied {}", m);
        }
    }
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

    let facts = load_facts(&mut db)?;
    let none = Facts::default();
    let mut panels: HashMap<NaiveDate, Vec<Company>> = HashMap::new();
    for r in &rows {
        let (ticker, date, issuer): (String, NaiveDate, i32) = (r.get(0), r.get(1), r.get(2));
        let day = MarketDay { market_value: r.get(4), price_to_book: r.get(5), earnings_yield: r.get(6),
                              roe: r.get(7), cost_of_equity: r.get(8), persistence: r.get(9) };
        panels.entry(date).or_default().push(company(&ticker, &r.get::<_, String>(3), date, day, facts.get(&issuer).unwrap_or(&none)));
    }

    let models = valuation::all();
    let last = *dates.last().unwrap();
    // The fit published: the last month-end with a full cross-section (the
    // month in progress has only the few listings priced so far).
    let most = panels.values().map(Vec::len).max().unwrap_or(0);
    let full = *dates.iter().rev().find(|d| panels.get(d).is_some_and(|p| p.len() * 2 >= most)).unwrap_or(&last);
    if arg.as_deref() == Some("--export-features") {
        return export(&models, &panels, &std::env::args().nth(2).ok_or("--export-features PATH")?);
    }
    // Only the fit, read from the store and nothing written to it.
    if std::env::args().nth(1).as_deref() == Some("--publish-only") {
        let path = std::env::args().nth(2).ok_or("--publish-only PATH")?;
        return publish(&models, panels.get(&full).ok_or("no companies at a month-end")?, full, &path);
    }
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
    if let (Some(path), Some(companies)) = (std::env::args().nth(1), panels.get(&full)) {
        publish(&models, companies, full, &path)?;
    }
    Ok(())
}

/// Every model fitted on `companies` at `date`, written to `path` as
/// valuation::Published.
fn publish(models: &[Box<dyn valuation::Model>], companies: &[Company], date: NaiveDate, path: &str) -> Result<(), Box<dyn Error>> {
    let published = valuation::publish(models, companies, &date.to_string());
    if let Some(dir) = std::path::Path::new(path).parent() { std::fs::create_dir_all(dir)? }
    std::fs::write(path, serde_json::to_vec(&published)?)?;
    eprintln!("published {} models fitted on {} companies at {} to {}", published.models.len(), companies.len(), date, path);
    Ok(())
}

fn write_score(tx: &mut postgres::Transaction, model: &str, date: Option<NaiveDate>, s: &valuation::Score) -> Result<(), Box<dyn Error>> {
    tx.execute("INSERT INTO model_score (model, date, n, typical, bias, within_15, within_25, r2) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        &[&model, &date, &(s.n as i32), &s.typical, &s.bias, &s.within_15, &s.within_25, &s.r2])?;
    Ok(())
}

/// The reported values the models use (valuation::inputs::ITEMS), by issuer,
/// each with the day it was filed, so a date sees only what was filed by
/// then.
fn load_facts(db: &mut Client) -> Result<HashMap<i32, Facts>, Box<dyn Error>> {
    let rows = db.query(
        "SELECT f.issuer_id, f.item, f.period::text, g.filed_at, f.period_end, f.value, f.currency::text
         FROM fact f JOIN filing g USING (accession)
         WHERE NOT f.derived AND ((f.item IN ('TotalDebt', 'StockholdersEquity') AND f.period = 'pit')
                                  OR (f.item IN ('ResearchAndDevelopment', 'NetIncome', 'NetCashProvidedByOperatingActivities') AND f.period = '12m'))", &[])?;
    let mut by: HashMap<i32, Vec<(String, String, Known)>> = HashMap::new();
    for r in rows {
        by.entry(r.get(0)).or_default().push((r.get(1), r.get(2), Known {
            filed: r.get(3), period_end: r.get(4), value: r.get(5), currency: r.get::<_, String>(6).trim().to_string(),
        }));
    }
    Ok(by.into_iter().map(|(i, v)| (i, Facts::new(v.iter().map(|(item, p, k)| (item.as_str(), p.as_str(), k.clone()))))).collect())
}

/// Every month-end's companies as a table for other learners (Create ML's
/// trees, Rust's): the date, the ticker and its fold (valuation::fold, the
/// folds the models here are scored on), the target, log price-to-book, and
/// the inputs, scale-free (each over book) so one fit serves any size; then
/// each model's out-of-fold value here, so all are scored on the same rows. The
/// industry is "sic" and its two digits, a category rather than a number.
/// A missing input is empty.
fn export(models: &[Box<dyn valuation::Model>], panels: &HashMap<NaiveDate, Vec<Company>>, path: &str) -> Result<(), Box<dyn Error>> {
    let mut w = csv::Writer::from_path(path)?;
    let mut header: Vec<String> = ["date", "ticker", "fold", "industry", "log_pb", "market_value", "book", "log_book",
        "roe", "earnings_to_book", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence"]
        .iter().map(|s| s.to_string()).collect();
    header.extend(models.iter().map(|m| format!("model_{}", m.name())));
    w.write_record(&header)?;
    let mut dates: Vec<&NaiveDate> = panels.keys().collect();
    dates.sort();
    let opt = |v: Option<f64>| v.filter(|x| x.is_finite()).map(|x| x.to_string()).unwrap_or_default();
    let mut n = 0;
    for date in dates {
        let companies = &panels[date];
        let values = cross_validate(models, companies, FOLDS);
        for (i, c) in companies.iter().enumerate() {
            let mut row = vec![date.to_string(), c.ticker.clone(), valuation::fold(&c.ticker, FOLDS).to_string(), format!("sic{}", c.industry),
                c.price_to_book().ln().to_string(), c.market_value.to_string(), c.book.to_string(), c.book.ln().to_string(),
                opt(c.roe), opt(c.earnings.map(|e| e / c.book)), opt(c.earnings_3y.map(|e| e / c.book)),
                opt(c.operating_cash_flow.map(|e| e / c.book)), opt(c.leverage), opt(c.rnd_to_book),
                opt(c.cost_of_equity), opt(c.persistence)];
            row.extend(values.iter().map(|v| opt(v[i])));
            w.write_record(&row)?;
            n += 1;
        }
    }
    w.flush()?;
    eprintln!("exported {} company-months to {}", n, path);
    Ok(())
}
