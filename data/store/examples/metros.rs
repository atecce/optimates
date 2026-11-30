//! Housing by metro area, as an asset priced against the 30-year mortgage
//! rate (housing.rs does the country, year by year, since 1994).
//!
//! For the largest metros with both of Zillow's series (zillow crate): the
//! typical asking rent over the typical home's value, twelve months' worth
//! (the gross rent yield); less `COSTS`, the net; the rent growth a price at
//! that yield assumes at the 30-year rate (r − net, as Gordon's model has
//! it); and what rents and prices did over the last five years.
//!
//! Zillow's two series measure different homes (rents: the typical rental,
//! apartments included; values: the typical home), so the yield is a
//! comparison across metros and over time more than an exact return.
//!
//!     cargo run --release -p store --example metros [N]   # N largest, 50

use std::collections::HashMap;
use std::error::Error;

use chrono::{Datelike, NaiveDate};

/// What owning costs a year, as a share of value (as in housing.rs).
const COSTS: f64 = 0.025;

/// Annualized growth from `years` before the last value to it.
fn growth(values: &[(NaiveDate, f64)], years: i32) -> Option<f64> {
    let &(last, v1) = values.last()?;
    let start = NaiveDate::from_ymd_opt(last.year() - years, last.month(), 1)?;
    let &(_, v0) = values.iter().find(|(d, _)| *d == start)?;
    Some((v1 / v0).powf(1.0 / years as f64) - 1.0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let n: usize = std::env::args().nth(1).map(|a| a.parse()).transpose()?.unwrap_or(50);
    let values: HashMap<u64, zillow::Region> = zillow::read("Metro_zhvi")?.into_iter().map(|r| (r.id, r)).collect();
    let mut rents = zillow::read("Metro_zori")?;
    rents.sort_by_key(|r| r.size_rank);
    let mortgage = store::sources::fred_series("MORTGAGE30US")?;
    let &(rate_day, rate) = mortgage.points().last().ok_or("no 30-year rate")?;
    let r = rate / 100.0;

    struct Row { name: String, gross: f64, rent5: Option<f64>, price5: Option<f64> }
    let mut rows = Vec::new();
    for rent in rents.iter().take(n + 1) {
        let Some(value) = values.get(&rent.id) else { continue };
        // The latest month both have.
        let Some(&(month, monthly)) = rent.values.iter().rev().find(|(d, _)| value.values.iter().any(|v| v.0 == *d)) else { continue };
        let price = value.values.iter().find(|v| v.0 == month).unwrap().1;
        rows.push((month, Row { name: rent.name.clone(), gross: 12.0 * monthly / price,
            rent5: growth(&rent.values, 5), price5: growth(&value.values, 5) }));
    }
    let month = rows.first().map(|r| r.0).ok_or("no regions")?;
    let (country, mut metros): (Vec<_>, Vec<_>) = rows.into_iter().map(|r| r.1).partition(|r| r.name == "United States");
    metros.sort_by(|a, b| b.gross.total_cmp(&a.gross));

    let pct = |v: Option<f64>| v.map(|v| format!("{:+5.1}%", 100.0 * v)).unwrap_or_else(|| "    —".into());
    println!("{}: rents and values as of {}; the 30-year rate {:.2}% ({}); costs {:.1}% of value\n",
        "Zillow", month.format("%B %Y"), rate, rate_day, 100.0 * COSTS);
    println!("{:<34} {:>6} {:>6} {:>10}   {:>12} {:>13}", "", "gross", "net", "implied g", "rents, 5 yr", "prices, 5 yr");
    for row in country.iter().chain(&metros) {
        let net = row.gross - COSTS;
        println!("{:<34} {:5.1}% {:5.1}% {:>10}   {:>12} {:>13}", row.name, 100.0 * row.gross, 100.0 * net,
            pct(Some(r - net)), pct(row.rent5), pct(row.price5));
    }
    println!("\nimplied g: the rent growth a year that prices assume at the 30-year rate; above the five \
              years' rent growth, prices are dear against r, below, cheap.");
    Ok(())
}
