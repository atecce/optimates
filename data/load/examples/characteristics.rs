//! The characteristics across companies (lib's equities::characteristics):
//! at a date, each listing's size, book-to-market, profitability and
//! investment from what it had filed by then, in its market's currency;
//! their distribution over every listing (the descriptive statistics); and
//! where the companies named sit in it, as percentiles.
//!
//!     cargo run --release -p load --example characteristics [-- [DATE] TICKER ...]
//!
//! DATE (YYYY-MM-DD) defaults to the latest market day stored.

use std::collections::HashMap;
use std::error::Error;

use chrono::NaiveDate;
use equities::characteristics::{characteristics, distribution, percentile, Characteristics, Distribution};
use equities::listing::{Report, Source};
use postgres::{Client, NoTls};

const NAMES: [&str; 4] = ["size", "book_to_market", "profitability", "investment"];

/// "1st", "2nd", "3rd", "11th", "42nd".
fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{}{}", n, suffix)
}

fn field(c: &Characteristics, i: usize) -> Option<f64> {
    [c.size, c.book_to_market, c.profitability, c.investment][i]
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let date: NaiveDate = match args.first().and_then(|a| a.parse().ok()) {
        Some(d) => { args.remove(0); d }
        None => db.query_one("SELECT max(date) FROM market", &[])?.get(0),
    };

    // Each listing's market value that day (or its latest before), in its
    // market's currency.
    let market: HashMap<String, (f64, String)> = db.query(
        "SELECT DISTINCT ON (ticker) ticker, market_cap, currency::text FROM market
         WHERE date <= $1 AND date > $1 - 10 AND market_cap > 0 ORDER BY ticker, date DESC", &[&date])?
        .iter().map(|r| (r.get(0), (r.get(1), r.get::<_, String>(2).trim().to_string()))).collect();
    let listings: Vec<(String, i32)> = db.query("SELECT ticker, issuer_id FROM listing", &[])?.iter().map(|r| (r.get(0), r.get(1))).collect();

    let mut each: HashMap<String, Characteristics> = HashMap::new();
    for (ticker, issuer) in &listings {
        let Some((cap, currency)) = market.get(ticker) else { continue };
        let reports: Vec<Report> = db.query(
            "SELECT f.item, f.period, f.period_end, f.currency::text, f.value, g.filed_at, g.accession
             FROM fact f JOIN filing g USING (accession)
             WHERE f.issuer_id = $1 AND g.source = $2 AND f.currency = $3 AND NOT f.derived
               AND f.item IN ('StockholdersEquity', 'TotalAssets', 'OperatingIncome')", &[issuer, &Source::of(ticker).name(), currency])?
            .iter().map(|r| Report {
                item: r.get(0), period: r.get(1), period_end: r.get(2), currency: r.get::<_, String>(3).trim().to_string(),
                value: r.get(4), filed_at: r.get(5), accession: r.get(6),
            }).collect();
        each.insert(ticker.clone(), characteristics(&reports, Some(*cap), date));
    }

    // Size compares across currencies only in dollars; the ratios don't care.
    let usd: Vec<&String> = each.keys().filter(|t| market[*t].1 == "USD").collect();
    let dists: Vec<Option<Distribution>> = (0..NAMES.len()).map(|i| {
        let values: Vec<f64> = if i == 0 { usd.iter().filter_map(|t| field(&each[*t], 0)).collect() }
                               else { each.values().filter_map(|c| field(c, i)).collect() };
        distribution(values)
    }).collect();

    println!("{} listings with a market value on {} (size: the {} in dollars)\n", each.len(), date, usd.len());
    println!("{:<16} {:>5} {:>10} {:>10} {:>10} {:>10} {:>10}", "", "n", "10th", "25th", "median", "75th", "90th");
    for (i, d) in dists.iter().enumerate() {
        let Some(d) = d else { continue };
        let show = |p: usize| if i == 0 { format!("${:.0}bn", d.breakpoints[p] / 1e9) } else { format!("{:.3}", d.breakpoints[p]) };
        println!("{:<16} {:>5} {:>10} {:>10} {:>10} {:>10} {:>10}", NAMES[i], d.n, show(10), show(25), show(50), show(75), show(90));
    }
    for t in &args {
        let t = t.to_uppercase();
        let Some(c) = each.get(&t) else { println!("\n{}: no market value on {}", t, date); continue };
        println!("\n{}:", t);
        for (i, d) in dists.iter().enumerate() {
            let (Some(d), Some(v)) = (d, field(c, i)) else { continue };
            if i == 0 && market[&t].1 != "USD" { continue }
            let shown = if i == 0 { format!("${:.0}bn", v / 1e9) } else { format!("{:.3}", v) };
            println!("  {:<16} {:>10}  {:>5} percentile", NAMES[i], shown, ordinal(percentile(d, v).round() as u32));
        }
    }
    Ok(())
}
