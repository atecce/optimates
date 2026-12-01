//! Berkshire and Apple: what each did with its earnings, how much of
//! Berkshire was Apple, and whether Berkshire's price moved with Apple's as
//! much as that share says it should (brk/README.md, "Retained earnings").
//!
//!     cargo run --release -p load --example brk_apple
//!
//! 1. Each fiscal year from 2016, net income, dividends and buybacks
//!    (XBRL, in Postgres): what was paid out and what kept.
//! 2. Each quarter end from Berkshire's first purchase, its Apple stake
//!    (`brk::APPLE_13F`, from its 13Fs) over its book value and its market
//!    value.
//! 3. Monthly total returns (Stooq, adjusted for dividends and splits) of
//!    Class B and Apple, by era of the stake: the correlation, and Berkshire's
//!    return on Apple's alone, with the market, and with the Fama-French
//!    factors and momentum (the `french` crate). If Berkshire
//!    were its Apple shares plus businesses that don't move with Apple
//!    beyond the market, Apple's coefficient would be the stake's share of
//!    Berkshire's market value, less the tax owed on the gain.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use stats::regression::least_squares;
use equities::companies::brk;
use postgres::{Client, NoTls};

/// The corporate rate on Berkshire's unrealized gain: a dollar Apple adds
/// to the stake adds 79 cents to Berkshire, the rest owed as deferred tax.
const TAX: f64 = 0.21;

const ERAS: [(&str, &str, &str); 4] = [
    ("2010-01-01", "2016-03-31", "before the stake"),
    ("2016-04-01", "2019-12-31", "building it"),
    ("2020-01-01", "2023-12-31", "at its largest"),
    ("2024-01-01", "2026-12-31", "sold down"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&load::default_url(), NoTls)?;

    // 1. Payouts.
    println!("1. Net income, and what was paid out ($bn, fiscal years)\n");
    println!("{:<6} {:>5} {:>9} {:>9} {:>9} {:>8} {:>9}", "", "year", "earned", "dividends", "buybacks", "paid out", "equity");
    for ticker in ["BRK-B", "AAPL"] {
        let rows = db.query(
            "SELECT extract(year FROM f.period_end)::int y,
                    max(f.value) FILTER (WHERE f.item = 'NetIncome'),
                    max(f.value) FILTER (WHERE f.item = 'DividendsPaid'),
                    max(f.value) FILTER (WHERE f.item = 'PaymentsRelatedToRepurchasesOfCommonStock')
             FROM fact_first f JOIN listing l USING (issuer_id)
             WHERE l.ticker = $1 AND f.period = '12m' AND f.period_end >= '2016-01-01'
               AND f.item IN ('NetIncome', 'DividendsPaid', 'PaymentsRelatedToRepurchasesOfCommonStock')
             GROUP BY 1 ORDER BY 1", &[&ticker])?;
        let equity: HashMap<i32, f64> = db.query(
            "SELECT extract(year FROM f.period_end)::int, f.value FROM fact_first f JOIN listing l USING (issuer_id)
             WHERE l.ticker = $1 AND f.item = 'StockholdersEquity' AND f.period_end >= '2015-01-01'
             ORDER BY f.period_end", &[&ticker])?.iter().map(|r| (r.get(0), r.get(1))).collect();
        let (mut earned, mut paid) = (0.0, 0.0);
        for r in &rows {
            let (y, ni, div, bb): (i32, Option<f64>, Option<f64>, Option<f64>) = (r.get(0), r.get(1), r.get(2), r.get(3));
            let (ni, div, bb) = (ni.unwrap_or(0.0), div.unwrap_or(0.0).abs(), bb.unwrap_or(0.0).abs());
            earned += ni;
            paid += div + bb;
            println!("{:<6} {:>5} {:>9.1} {:>9.1} {:>9.1} {:>7.0}% {:>9.0}", ticker, y, ni / 1e9, div / 1e9, bb / 1e9,
                     100.0 * (div + bb) / ni, equity.get(&y).map_or(f64::NAN, |e| e / 1e9));
        }
        println!("{:<6} {:>5} {:>9.1} {:>19.1} {:>7.0}%\n", ticker, "all", earned / 1e9, paid / 1e9, 100.0 * paid / earned);
    }

    // 2. The stake's share of Berkshire.
    println!("2. Berkshire's Apple stake, against its book and market value ($bn)\n");
    println!("{:<11} {:>7} {:>7} {:>8} {:>7} {:>8}", "quarter", "Apple", "book", "of book", "market", "of mkt");
    let book: BTreeMap<NaiveDate, f64> = db.query(
        "SELECT f.period_end, f.value FROM fact_first f JOIN listing l USING (issuer_id)
         WHERE l.ticker = 'BRK-B' AND f.item = 'StockholdersEquity'", &[])?.iter().map(|r| (r.get(0), r.get(1))).collect();
    let mcap: BTreeMap<NaiveDate, f64> = db.query(
        "SELECT date, market_cap FROM market WHERE ticker = 'BRK-B' AND market_cap > 0", &[])?.iter().map(|r| (r.get(0), r.get(1))).collect();
    let mut weight: BTreeMap<NaiveDate, f64> = BTreeMap::new();  // of market value, by quarter end
    for &(d, _, v) in &brk::APPLE_13F {
        let d = NaiveDate::parse_from_str(d, "%Y-%m-%d")?;
        let b = book.get(&d).copied();
        let m = mcap.range(..=d).next_back().map(|(_, m)| *m);
        if let Some(m) = m { weight.insert(d, v / m); }
        println!("{:<11} {:>7.1} {:>7} {:>7} {:>7} {:>7}", d, v / 1e9,
                 b.map_or("".into(), |b| format!("{:.0}", b / 1e9)), b.map_or("".into(), |b| format!("{:.0}%", 100.0 * v / b)),
                 m.map_or("".into(), |m| format!("{:.0}", m / 1e9)), m.map_or("".into(), |m| format!("{:.0}%", 100.0 * v / m)));
    }

    // 3. Returns.
    let mut px: HashMap<&str, BTreeMap<(i32, u32), f64>> = HashMap::new();
    for s in ["BRK-B", "AAPL"] {
        px.insert(s, db.query("SELECT date, close FROM stooq_month WHERE symbol = $1", &[&s])?.iter()
            .map(|r| { let d: NaiveDate = r.get(0); ((d.year(), d.month()), r.get::<_, f64>(1)) }).collect());
    }
    let ret = |s: &str, ym: (i32, u32)| -> Option<f64> {
        let prev = if ym.1 == 1 { (ym.0 - 1, 12) } else { (ym.0, ym.1 - 1) };
        Some(px[s].get(&ym)? / px[s].get(&prev)? - 1.0)
    };
    let factors = french::factors()?;
    println!("\n3. Monthly total returns over the risk-free rate: Berkshire (Class B) on Apple's\n");
    println!("{:<28} {:>6} {:>5} {:>12} {:>15} {:>15} {:>9}", "", "months", "corr", "alone", "with market", "with factors³", "predicted");
    for (from, to, name) in ERAS {
        let (from, to) = (NaiveDate::parse_from_str(from, "%Y-%m-%d")?, NaiveDate::parse_from_str(to, "%Y-%m-%d")?);
        let (mut y, mut alone, mut market, mut all, mut w) = (vec![], vec![], vec![], vec![], vec![]);
        for &(yr, mo) in px["BRK-B"].keys() {
            let d = NaiveDate::from_ymd_opt(yr, mo, 1).unwrap();
            if d < from || d > to { continue }
            let (Some(rb), Some(ra), Some(f)) = (ret("BRK-B", (yr, mo)), ret("AAPL", (yr, mo)), factors.get(&d)) else { continue };
            let a = ra - f.rf;
            y.push(rb - f.rf);
            alone.push(vec![1.0, a]);
            market.push(vec![1.0, a, f.mkt_rf]);
            all.push(vec![1.0, a, f.mkt_rf, f.smb, f.hml, f.rmw, f.cma, f.mom]);
            // The stake at the quarter end before the month began.
            w.push(weight.range(..d).next_back().map_or(0.0, |(_, w)| *w));
        }
        if y.len() < 24 { continue }
        let show = |x: &[Vec<f64>]| least_squares(x, &y, 0.0).map_or("".to_string(), |f| format!("{:+.2} (t {:+.1})", f.coefficients[1], f.t_stats[1]));
        let a: Vec<f64> = alone.iter().map(|r| r[1]).collect();
        let corr = cov(&y, &a) / (cov(&y, &y) * cov(&a, &a)).sqrt();
        println!("{:<28} {:>6} {:>5.2} {:>12} {:>15} {:>15} {:>9.2}",
                 format!("{}–{} {}", from.year(), to.year().min(2026), name), y.len(), corr,
                 show(&alone), show(&market), show(&all), (1.0 - TAX) * w.iter().sum::<f64>() / w.len() as f64);
    }
    println!("\nApple's coefficient in Berkshire's monthly return: alone; with the market; with the market and");
    println!("³ the Fama-French size, value, profitability and investment factors and momentum. Predicted: the");
    println!("stake's average share of Berkshire's market value, times {:.2} (the deferred tax on the gain).", 1.0 - TAX);
    Ok(())
}

fn cov(x: &[f64], y: &[f64]) -> f64 {
    let (mx, my) = (x.iter().sum::<f64>() / x.len() as f64, y.iter().sum::<f64>() / y.len() as f64);
    x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum::<f64>() / (x.len() as f64 - 1.0)
}

