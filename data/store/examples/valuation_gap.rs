//! Does a valuation model's gap from the market predict returns? (MODELS.md,
//! "Why explaining the level isn't predicting the return".) Each month-end,
//! the companies sorted by log(model value / market value), the model's
//! values from store-valuation (out of sample); the return of the next
//! month from Stooq's prices, adjusted for splits and dividends (total
//! returns). The cheapest fifth (model far above market) less the dearest,
//! held a month, against the Fama-French five factors and momentum.
//!
//!     cargo run --release -p store --example valuation_gap [-- MODEL]   # default fitted_both
//!
//! The companies are those store-valuation values: today's S&P 500 and the
//! rest with market values, survivors all.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use backtest::factors::factor_test;
use chrono::{Datelike, NaiveDate};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let model = std::env::args().nth(1).unwrap_or_else(|| "fitted_both".to_string());
    let mut db = Client::connect(&store::default_url(), NoTls)?;

    // Each company's gap at each month-end.
    let gaps = db.query(
        "SELECT v.ticker, v.date, ln(v.value / m.market_cap)
         FROM model_value v JOIN listing l USING (ticker)
              JOIN market m ON m.ticker = v.ticker AND m.date = v.date AND m.currency = l.currency
         WHERE v.model = $1 AND m.market_cap > 0", &[&model])?;
    // Stooq's month-end prices, by symbol and month.
    let mut prices: HashMap<(String, i32, u32), f64> = HashMap::new();
    for r in db.query("SELECT symbol, date, close FROM stooq_month WHERE close > 0", &[])? {
        let (s, d, c): (String, NaiveDate, f64) = (r.get(0), r.get(1), r.get(2));
        prices.insert((s, d.year(), d.month()), c);
    }

    let mut by_month: BTreeMap<NaiveDate, Vec<(f64, f64)>> = BTreeMap::new();
    let (mut matched, mut missing) = (0, 0);
    for r in &gaps {
        let (ticker, date, gap): (String, NaiveDate, f64) = (r.get(0), r.get(1), r.get(2));
        let next = date.checked_add_months(chrono::Months::new(1)).unwrap();
        let (Some(a), Some(b)) = (prices.get(&(ticker.clone(), date.year(), date.month())),
                                  prices.get(&(ticker, next.year(), next.month()))) else { missing += 1; continue };
        matched += 1;
        let month = NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap();
        // Cheap (model above market) sorts high: highest fifth less lowest.
        by_month.entry(month).or_default().push((gap, b / a - 1.0));
    }
    println!("{}: {} company-months with next month's return ({} without a Stooq price)", model, matched, missing);
    let factors = french::factors()?;
    println!("\n{}\n{}", &format!("Cheapest fifth by {} less the dearest, held a month:", model), factor_test(&by_month, &factors));
    Ok(())
}
