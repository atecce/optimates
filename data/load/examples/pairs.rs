//! A basket against a basket: long one set of stocks, short another, from
//! their daily total returns (the price table's adjusted closes) over the
//! days all of them traded. Prints, in Markdown:
//!
//! - every pair's correlation, the whole matrix;
//! - each basket, equally weighted and weighted by the inverse of each
//!   name's volatility (so each adds about the same risk): its return and
//!   volatility, the two baskets' correlation, and the hedge ratio (the
//!   short that leaves the least variance: lib's backtest::portfolio);
//! - the long-short two ways, a dollar short for each dollar long, and the
//!   hedge ratio's: return, volatility, Sharpe (self-financing, so over
//!   nothing), worst fall, its beta to the S&P 500 (SPY's month-ends, from
//!   Stooq), and each calendar year;
//! - a year ahead, drawn two ways (backtest::simulate): from the names'
//!   covariance, with and without their past drift, and from the spread's
//!   own days in blocks of a month.
//!
//!     cargo run --release -p load --example pairs -- \
//!         LONG=GOOGL,MSFT,META,AMZN SHORT=CRM,NOW,WDAY,ADBE,INTU [FROM=2019-10-01]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use backtest::portfolio::{correlation, hedge_ratio, max_drawdown, Returns};
use backtest::simulate::{bootstrap, monte_carlo, quantile};
use chrono::{Datelike, NaiveDate};
use postgres::{Client, NoTls};

const DAYS: f64 = 252.0;

fn stats(r: &[f64]) -> (f64, f64) {
    let rows = vec![r.to_vec()];
    let ret = Returns(&rows);
    (ret.means()[0] * DAYS, ret.covariance()[0][0].sqrt() * DAYS.sqrt())
}

fn pct(x: f64) -> String {
    format!("{:.1}", x * 100.0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut long: Vec<String> = Vec::new();
    let mut short: Vec<String> = Vec::new();
    let mut from = NaiveDate::from_ymd_opt(2019, 10, 1).unwrap();
    for a in std::env::args().skip(1) {
        let list = |v: &str| v.split(',').map(|t| t.trim().to_uppercase()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
        if let Some(v) = a.strip_prefix("LONG=") { long = list(v) }
        else if let Some(v) = a.strip_prefix("SHORT=") { short = list(v) }
        else if let Some(v) = a.strip_prefix("FROM=") { from = v.parse()? }
    }
    if long.is_empty() || short.is_empty() {
        return Err("usage: pairs LONG=A,B SHORT=C,D [FROM=YYYY-MM-DD]".into());
    }
    let names: Vec<String> = long.iter().chain(&short).cloned().collect();
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut closes: BTreeMap<String, BTreeMap<NaiveDate, f64>> = BTreeMap::new();
    for r in db.query("SELECT ticker, date, adj_close FROM price WHERE ticker = ANY($1) AND date >= $2 AND adj_close > 0", &[&names, &from])? {
        closes.entry(r.get(0)).or_default().insert(r.get(1), r.get(2));
    }
    let missing: Vec<&String> = names.iter().filter(|n| !closes.contains_key(*n)).collect();
    if !missing.is_empty() {
        return Err(format!("no daily prices for {:?}", missing).into());
    }
    // The days every name traded.
    let days: Vec<NaiveDate> = {
        let mut sets = closes.values().map(|c| c.keys().copied().collect::<BTreeSet<_>>());
        let first = sets.next().unwrap();
        sets.fold(first, |a, b| a.intersection(&b).copied().collect()).into_iter().collect()
    };
    let returns: Vec<Vec<f64>> = names.iter().map(|n| days.windows(2).map(|w| closes[n][&w[1]] / closes[n][&w[0]] - 1.0).collect()).collect();
    let ret = Returns(&returns);
    let (means, cov) = (ret.means(), ret.covariance());
    let corr = correlation(&cov);
    let vol: Vec<f64> = (0..names.len()).map(|i| cov[i][i].sqrt() * DAYS.sqrt()).collect();

    println!("{} trading days, {} to {}.\n", days.len() - 1, days[0], days.last().unwrap());
    println!("## The matrix\n\nEach pair's correlation of daily returns; on the diagonal, each name's volatility a year (%).\n");
    println!("| | {} |\n|---|{}", names.join(" | "), "---|".repeat(names.len()));
    for i in 0..names.len() {
        let cells: Vec<String> = (0..names.len()).map(|j| if i == j { format!("*{}*", pct(vol[i]).trim_end_matches(".0")) } else { format!("{:.2}", corr[i][j]) }).collect();
        println!("| **{}** | {} |", names[i], cells.join(" | "));
    }
    let k = long.len();
    let avg = |a: std::ops::Range<usize>, b: std::ops::Range<usize>| {
        let mut s = (0.0, 0);
        for i in a.clone() { for j in b.clone() { if i != j && (a != b || i < j) { s.0 += corr[i][j]; s.1 += 1 } } }
        s.0 / s.1.max(1) as f64
    };
    let n = names.len();
    println!("\nAverage correlation: within the long basket {:.2}, within the short {:.2}, between them {:.2}.",
        avg(0..k, 0..k), avg(k..n, k..n), avg(0..k, k..n));

    // SPY's month-ends, for the spread's market beta.
    let mut spy: BTreeMap<(i32, u32), f64> = BTreeMap::new();
    let mut prev: Option<f64> = None;
    for r in db.query("SELECT date, close FROM stooq_month WHERE upper(symbol) = 'SPY' AND close > 0 ORDER BY date", &[])? {
        let (d, c): (NaiveDate, f64) = (r.get(0), r.get(1));
        if let Some(p) = prev { spy.insert((d.year(), d.month()), c / p - 1.0); }
        prev = Some(c);
    }

    println!("\n## The baskets, and the trade\n");
    let mut spreads: Vec<(String, Vec<f64>, Vec<f64>)> = Vec::new();
    println!("| Weighting | Long % a year | Volatility % | Short % a year | Volatility % | Correlation | Hedge ratio |\n|---|---|---|---|---|---|---|");
    for (label, inverse) in [("equal", false), ("inverse volatility", true)] {
        let weigh = |idx: std::ops::Range<usize>| {
            let raw: Vec<f64> = idx.clone().map(|i| if inverse { 1.0 / vol[i] } else { 1.0 }).collect();
            let total: f64 = raw.iter().sum();
            raw.into_iter().map(|w| w / total).collect::<Vec<f64>>()
        };
        let (wl, ws) = (weigh(0..k), weigh(k..n));
        let basket = |w: &[f64], off: usize| (0..days.len() - 1).map(|t| w.iter().enumerate().map(|(i, wi)| wi * returns[off + i][t]).sum()).collect::<Vec<f64>>();
        let (l, s) = (basket(&wl, 0), basket(&ws, k));
        let (ml, vl) = stats(&l);
        let (ms, vs) = stats(&s);
        let rows = vec![l.clone(), s.clone()];
        let c = correlation(&Returns(&rows).covariance())[0][1];
        let h = hedge_ratio(&l, &s);
        println!("| {} | {} | {} | {} | {} | {:.2} | {:.2} |", label, pct(ml), pct(vl), pct(ms), pct(vs), c, h);
        let mut weights: Vec<f64> = wl.clone();
        weights.extend(ws.iter().map(|w| -w));
        spreads.push((format!("{}, a dollar short a dollar long", label), (0..l.len()).map(|t| l[t] - s[t]).collect(), weights.clone()));
        let mut hedged = wl.clone();
        hedged.extend(ws.iter().map(|w| -w * h));
        spreads.push((format!("{}, short {:.2} a dollar long", label, h), (0..l.len()).map(|t| l[t] - h * s[t]).collect(), hedged));
    }

    println!("\n| The long-short | % a year | Volatility % | Sharpe | Worst fall % | Beta to the S&P 500 |\n|---|---|---|---|---|---|");
    for (label, r, _) in &spreads {
        let (m, v) = stats(r);
        // Monthly: the spread compounded within each month, against SPY's.
        let mut month: BTreeMap<(i32, u32), f64> = BTreeMap::new();
        for (t, x) in r.iter().enumerate() {
            let d = days[t + 1];
            let e = month.entry((d.year(), d.month())).or_insert(1.0);
            *e *= 1.0 + x;
        }
        let pairs: Vec<(f64, f64)> = month.iter().filter_map(|(ym, w)| spy.get(ym).map(|s| (w - 1.0, *s))).collect();
        let (xs, ms): (Vec<f64>, Vec<f64>) = pairs.iter().copied().unzip();
        let beta = hedge_ratio(&xs, &ms);
        println!("| {} | {} | {} | {:.2} | {} | {:.2} |", label, pct(m), pct(v), if v > 0.0 { m / v } else { 0.0 }, pct(max_drawdown(r)), beta);
    }
    println!("\nEach calendar year, compounded (%):\n");
    let years: BTreeSet<i32> = days.iter().skip(1).map(|d| d.year()).collect();
    println!("| The long-short | {} |\n|---|{}", years.iter().map(|y| y.to_string()).collect::<Vec<_>>().join(" | "), "---|".repeat(years.len()));
    for (label, r, _) in &spreads {
        let cells: Vec<String> = years.iter().map(|y| {
            let w: f64 = r.iter().enumerate().filter(|(t, _)| days[t + 1].year() == *y).map(|(_, x)| 1.0 + x).product();
            pct(w - 1.0)
        }).collect();
        println!("| {} | {} |", label, cells.join(" | "));
    }

    println!("\n## A year ahead\n\n10,000 paths of 252 days each: from the names' covariance (jointly normal), with their past average returns and with none (the risk alone); and from the spread's own history, in blocks of 21 days.\n");
    println!("| The long-short | Drawn | 5th percentile % | Median % | 95th percentile % | Chance of a loss % |\n|---|---|---|---|---|---|");
    let zero = vec![0.0; n];
    for (label, r, weights) in &spreads {
        let draws: Vec<(&str, Vec<f64>)> = vec![
            ("covariance, past drift", monte_carlo(weights, &means, &cov, 252, 10_000, 42).unwrap_or_default()),
            ("covariance, no drift", monte_carlo(weights, &zero, &cov, 252, 10_000, 42).unwrap_or_default()),
            ("its history, monthly blocks", bootstrap(r, 252, 10_000, 21, 42)),
        ];
        for (how, p) in draws {
            if p.is_empty() { continue }
            let loss = p.iter().filter(|x| **x < 0.0).count() as f64 / p.len() as f64;
            println!("| {} | {} | {} | {} | {} | {:.0} |", label, how, pct(quantile(&p, 0.05)), pct(quantile(&p, 0.5)), pct(quantile(&p, 0.95)), loss * 100.0);
        }
    }
    Ok(())
}
