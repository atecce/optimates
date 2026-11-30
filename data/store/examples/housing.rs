//! Housing as an asset class next to stocks, with the 30-year fixed
//! mortgage rate as housing's r (the stocks' is the 10-year plus 4%).
//!
//! Each year, December to December:
//!
//! - prices: S&P CoreLogic Case-Shiller US national index (FRED CSUSHPINSA);
//! - rents: the CPI's rent of primary residence (CUSR0000SEHA), an index; a
//!   level of rent over price needs one anchor, `ANCHOR`, after which the
//!   yield moves with rents over prices (as Jordà, Schularick and Taylor's
//!   "The Rate of Return on Everything", 2019, build theirs);
//! - net rent yield: gross less `COSTS` (taxes, insurance, upkeep,
//!   depreciation), a share of value;
//! - housing's total return: the year's price change plus the net yield at
//!   its start, unlevered;
//! - r: the 30-year rate (MORTGAGE30US), the year's last week;
//! - implied growth: r less the net yield, the rent growth a price at that
//!   yield assumes (Gordon: P = net rent / (r − g));
//! - stocks: SPY's dividend-adjusted closes (the tiingo cache), total
//!   return.
//!
//!     cargo run --release -p store --example housing

use std::error::Error;

use chrono::{Datelike, NaiveDate};
use equities::series::Series;

/// Gross rent over price, when both are known: the American Community
/// Survey's 2023 one-year estimates, median gross rent ($1,406 a month)
/// over the median value of owner-occupied homes ($303,400): 5.56%. Medians
/// of different stocks of homes (rented against owned), so an approximation;
/// the shape of the series doesn't depend on it, its level does.
const ANCHOR: (i32, f64) = (2023, 1406.0 * 12.0 / 303_400.0);

/// What owning costs a year, as a share of value: property tax, insurance,
/// maintenance and depreciation (an assumption, about what Jordà et al.
/// deduct).
const COSTS: f64 = 0.025;

/// The levered owner's down payment, a share of the price; the rest is
/// borrowed at the 30-year rate at the year's start, interest only (no
/// amortization, no tax deduction, no transaction costs): a buyer each
/// year, as the unlevered return is.
const DOWN: f64 = 0.2;

/// A monthly series's December value.
fn december(s: &Series, year: i32) -> Option<f64> {
    s.month(year, 12)
}

/// A weekly or daily series's last value on or before December 31st.
fn year_end(s: &Series, year: i32) -> Option<f64> {
    s.at(NaiveDate::from_ymd_opt(year, 12, 31)?).filter(|(d, _)| d.year() == year).map(|(_, v)| v)
}

fn stats(v: &[f64]) -> (f64, f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let geo = v.iter().map(|x| (1.0 + x).ln()).sum::<f64>() / n;
    (mean, sd, geo.exp() - 1.0)
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (stats(a).0, stats(b).0);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    cov / (va * vb).sqrt()
}

fn main() -> Result<(), Box<dyn Error>> {
    let prices = store::sources::fred_series("CSUSHPINSA")?;
    let rents = store::sources::fred_series("CUSR0000SEHA")?;
    let mortgage = store::sources::fred_series("MORTGAGE30US")?;
    let spy = Series::new(tiingo::Cache::new(tiingo::Cache::default_dir()).prices("SPY")?
        .iter().filter_map(|p| Some((p.day()?, p.adj_close))));

    // Gross yield in December of `year`, from the anchor.
    let (ay, ag) = ANCHOR;
    let (ap, ar) = (december(&prices, ay).ok_or("no anchor price")?, december(&rents, ay).ok_or("no anchor rent")?);
    let gross = |year: i32| Some(ag * (december(&rents, year)? / ar) / (december(&prices, year)? / ap));

    println!("year   prices  rents  gross  net    housing  levered  S&P 500  30y    implied g");
    let (mut house, mut stock, mut over_r, mut implied, mut levered) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let last = prices.points().last().map(|p| p.0.year()).unwrap_or(0);
    for year in 1994..=last {
        let (Some(p0), Some(p1), Some(r0), Some(r1), Some(g0)) = (december(&prices, year - 1), december(&prices, year),
            december(&rents, year - 1), december(&rents, year), gross(year - 1)) else { continue };
        let (Some(s0), Some(s1), Some(m)) = (year_end(&spy, year - 1), year_end(&spy, year), year_end(&mortgage, year - 1)) else { continue };
        let net = g0 - COSTS;
        let h = p1 / p0 - 1.0 + net;
        // Levered: the house's return on the down payment, less interest on the rest.
        let l = (h - (1.0 - DOWN) * m / 100.0) / DOWN;
        let s = s1 / s0 - 1.0;
        println!("{}  {:+6.1}% {:+5.1}%  {:4.1}%  {:4.1}%  {:+6.1}%  {:+6.1}%  {:+6.1}%  {:4.1}%  {:+5.1}%",
            year, 100.0 * (p1 / p0 - 1.0), 100.0 * (r1 / r0 - 1.0), 100.0 * g0, 100.0 * net, 100.0 * h, 100.0 * l, 100.0 * s,
            m, m - 100.0 * net);
        house.push(h);
        levered.push(l);
        stock.push(s);
        over_r.push(h - m / 100.0);
        implied.push(m / 100.0 - net);
    }
    let (hm, hs, hg) = stats(&house);
    let (sm, ss, sg) = stats(&stock);
    println!("\n{} years (prices and rents to {}; the yield's level from the {} anchor, costs {:.1}% of value)",
        house.len(), last, ay, 100.0 * COSTS);
    println!("  housing: mean {:+.1}% a year, sd {:.1}%, compounded {:+.1}%", 100.0 * hm, 100.0 * hs, 100.0 * hg);
    println!("  S&P 500: mean {:+.1}% a year, sd {:.1}%, compounded {:+.1}%", 100.0 * sm, 100.0 * ss, 100.0 * sg);
    let (lm, ls, lg) = stats(&levered);
    println!("  housing levered ({:.0}% down, the rest at the 30-year rate): mean {:+.1}% a year, sd {:.1}%, compounded {:+.1}%; years lost: {}",
        100.0 * DOWN, 100.0 * lm, 100.0 * ls, 100.0 * lg, levered.iter().filter(|l| **l < 0.0).count());
    println!("  correlation of the two: {:+.2}", correlation(&house, &stock));
    println!("  housing over the 30-year rate at the year's start: {:+.1}% a year on average", 100.0 * stats(&over_r).0);
    // Now: the latest month both prices and rents have.
    let month = prices.points().last().map(|p| p.0).ok_or("no prices")?;
    let now = rents.month(month.year(), month.month())
        .map(|rent| ag * (rent / ar) / (prices.points().last().unwrap().1 / ap));
    if let (Some(g), Some(now)) = (implied.last(), now) {
        let m = mortgage.points().last().map(|p| p.1).unwrap_or(f64::NAN);
        println!("  now ({month}): gross yield {:.1}%, net {:.1}%, the 30-year {:.2}%: prices assume rents grow {:.1}% a year (last year's start: {:.1}%)",
            100.0 * now, 100.0 * (now - COSTS), m, m - 100.0 * (now - COSTS), 100.0 * g);
    }
    Ok(())
}
