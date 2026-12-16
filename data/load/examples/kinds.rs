//! Models fitted within each kind of business against one fitted across
//! all: log price-to-book from the valuation inputs (book, returns on it,
//! cash flow, leverage, R&D, the cost of equity and persistence), by least
//! boosted trees (lib's learn), on every company together,
//! and separately for the financials (SIC 60-67: books that accumulate)
//! and for the rest (operations). Each company is valued by fits that never
//! saw it that month (load-valuation's folds), on each December since 2016
//! and the latest month; scored by the typical error (the geometric mean of
//! how far off each value is), for each kind.
//!
//!     load-valuation --export-features features.csv
//!     cargo run --release -p load --example kinds -- features.csv

use std::collections::BTreeMap;
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use equities::learn::{fit_predict, Learner};

const FEATURES: &[&str] = &["log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence"];
const FOLDS: usize = 5;

struct Row {
    date: NaiveDate,
    fold: usize,
    financial: bool,
    log_pb: f64,
    x: Vec<f64>,
}

fn read(path: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let mut r = csv::Reader::from_path(path)?;
    let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or(format!("no column {}", name));
    let (date, fold, industry, log_pb) = (col("date")?, col("fold")?, col("industry")?, col("log_pb")?);
    let features: Vec<usize> = FEATURES.iter().map(|f| col(f)).collect::<Result<_, _>>()?;
    let mut rows = Vec::new();
    for rec in r.records() {
        let rec = rec?;
        let num = |i: usize| rec[i].parse::<f64>().unwrap_or(f64::NAN);
        let sic: u32 = rec[industry].trim_start_matches("sic").parse().unwrap_or(0);
        let row = Row { date: rec[date].parse()?, fold: rec[fold].parse()?, financial: (60..=67).contains(&sic),
                        log_pb: num(log_pb), x: features.iter().map(|i| num(*i)).collect() };
        if row.log_pb.is_finite() { rows.push(row) }
    }
    Ok(rows)
}

/// For least squares: each input, zero where missing, beside a missing flag.
fn linear_x(r: &Row) -> Vec<f64> {
    r.x.iter().flat_map(|v| if v.is_finite() { [*v, 0.0] } else { [0.0, 1.0] }).collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let rows = read(&std::env::args().nth(1).ok_or("features.csv")?)?;
    let mut count: BTreeMap<NaiveDate, usize> = BTreeMap::new();
    for r in &rows { *count.entry(r.date).or_default() += 1 }
    let most = count.values().copied().max().unwrap_or(0);
    let mut dates: Vec<NaiveDate> = count.keys().copied().filter(|d| d.month() == 12 && d.year() >= 2016).collect();
    if let Some(last) = count.iter().rev().find(|(_, n)| **n * 2 >= most).map(|(d, _)| *d) { if !dates.contains(&last) { dates.push(last) } }
    let trees = || Learner::BoostedTrees { rounds: 300, depth: 5, learning_rate: 0.1, classify: false };
    // Absolute log errors, by (learner, kind).
    let mut errors: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
    for &date in &dates {
        for fold in 0..FOLDS {
            let train: Vec<&Row> = rows.iter().filter(|r| r.date == date && r.fold != fold).collect();
            let test: Vec<&Row> = rows.iter().filter(|r| r.date == date && r.fold == fold).collect();
            if train.len() < 50 || test.is_empty() { continue }
            // One fit for all, and a fit within each kind.
            let mut fits: Vec<(&str, Vec<&Row>, Vec<&Row>)> = vec![("all together", train.clone(), test.clone())];
            for financial in [true, false] {
                let tr: Vec<&Row> = train.iter().copied().filter(|r| r.financial == financial).collect();
                let te: Vec<&Row> = test.iter().copied().filter(|r| r.financial == financial).collect();
                fits.push(("within its kind", tr, te));
            }
            for (how, tr, te) in fits {
                if tr.len() < 30 || te.is_empty() { continue }
                let y: Vec<f64> = tr.iter().map(|r| r.log_pb).collect();
                // Least squares' columns that vary in the training rows (a flag never
                // set would make the system singular).
                let lx: Vec<Vec<f64>> = tr.iter().map(|r| linear_x(r)).collect();
                let keep: Vec<usize> = (0..lx[0].len()).filter(|j| lx.iter().any(|r| r[*j] != lx[0][*j])).collect();
                let pick = |r: Vec<f64>| keep.iter().map(|j| r[*j]).collect::<Vec<f64>>();
                // Least squares on these raw ratios is badly specified (outliers in
                // returns on book make it explode within a kind); valuation's fitted
                // models take logs, and are the linear reference. Trees only here.
                let _ = (&lx, &pick);
                for (learner, l, x, tx) in [
                    ("boosted trees", trees(), tr.iter().map(|r| r.x.clone()).collect(), te.iter().map(|r| r.x.clone()).collect()),
                ] {
                    let p = fit_predict(l, x, y.clone(), tx);
                    if p.len() != te.len() { continue }
                    for (r, v) in te.iter().zip(&p) {
                        let kind = if r.financial { "financials" } else { "operations" };
                        let name: &str = Box::leak(format!("{}, {}", learner, how).into_boxed_str());
                        errors.entry((name, kind)).or_default().push((v - r.log_pb).abs());
                    }
                }
            }
        }
    }
    println!("{} test dates; typical error (geometric mean of how far off), by kind of business", dates.len());
    println!("{:<34} {:>12} {:>12}", "", "financials", "operations");
    let names: Vec<&str> = { let mut n: Vec<&str> = errors.keys().map(|k| k.0).collect(); n.dedup(); n };
    for name in names {
        let typical = |kind: &str| errors.get(&(name, kind)).map(|e| (e.iter().sum::<f64>() / e.len() as f64).exp());
        let cell = |v: Option<f64>| v.map(|t| format!("{:.3}x", t)).unwrap_or("-".into());
        println!("{:<34} {:>12} {:>12}", name, cell(typical("financials")), cell(typical("operations")));
    }
    Ok(())
}
