//! Gradient-boosted trees against the valuation models, Apple's against
//! Rust's: Create ML's MLBoostedTreeRegressor (trees.swift, beside this)
//! and forust-ml, each predicting log price-to-book from the inputs the
//! fitted models use, scored the way those are (valuation::score: the
//! typical error, R² of log price-to-book), on the same companies and the
//! same folds (valuation::fold: a company is valued by trees that never saw
//! it that date).
//!
//!     load-valuation --export-features features.csv
//!     cargo run --release -p load --example trees -- split features.csv DIR
//!     swift data/load/examples/trees.swift DIR        # Create ML (macOS)
//!     cargo run --release -p load --example trees -- bench features.csv DIR
//!
//! Each December's month-end since 2016, and the latest full month, is a
//! test date. Two windows of training: the month itself (other folds'
//! companies that date, as the fitted models have) and five years up to it
//! (other folds' companies at every month-end in them: history the fitted
//! models don't use). Both learners take the same hyperparameters: 300
//! rounds, depth 5, step 0.1.

use std::collections::BTreeMap;
use std::error::Error;
use std::time::Instant;

use chrono::{Datelike, Months, NaiveDate};
use forust_ml::objective::ObjectiveType;
use forust_ml::{GradientBooster, Matrix};
use valuation::Score;

/// The inputs, as export_features writes them; the industry goes first,
/// a category ("sic36") for Create ML and its two digits for forust.
const FEATURES: &[&str] = &["log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence"];
const WINDOWS: &[(&str, u32)] = &[("month", 0), ("5y", 60)];
const FOLDS: usize = 5;

struct Row {
    date: NaiveDate,
    ticker: String,
    fold: usize,
    industry: String,
    log_pb: f64,
    market_value: f64,
    book: f64,
    /// FEATURES, NaN where missing.
    x: Vec<f64>,
    /// Each valuation model's out-of-fold value, by name.
    models: Vec<(String, Option<f64>)>,
}

fn read(path: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let mut r = csv::Reader::from_path(path)?;
    let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or(format!("no column {}", name));
    let (date, ticker, fold, industry, log_pb, mv, book) =
        (col("date")?, col("ticker")?, col("fold")?, col("industry")?, col("log_pb")?, col("market_value")?, col("book")?);
    let features: Vec<usize> = FEATURES.iter().map(|f| col(f)).collect::<Result<_, _>>()?;
    let models: Vec<(usize, String)> = header.iter().enumerate()
        .filter_map(|(i, h)| h.strip_prefix("model_").map(|m| (i, m.to_string()))).collect();
    let mut rows = Vec::new();
    for rec in r.records() {
        let rec = rec?;
        let num = |i: usize| rec[i].parse::<f64>().unwrap_or(f64::NAN);
        rows.push(Row {
            date: rec[date].parse()?, ticker: rec[ticker].to_string(), fold: rec[fold].parse()?,
            industry: rec[industry].to_string(), log_pb: num(log_pb), market_value: num(mv), book: num(book),
            x: features.iter().map(|i| num(*i)).collect(),
            models: models.iter().map(|(i, m)| (m.clone(), rec[*i].parse::<f64>().ok())).collect(),
        });
    }
    Ok(rows)
}

/// Each December's last month-end since 2016, and the latest month-end
/// with at least half the most companies any has (the month in progress
/// has few).
fn test_dates(rows: &[Row]) -> Vec<NaiveDate> {
    let mut count: BTreeMap<NaiveDate, usize> = BTreeMap::new();
    for r in rows { *count.entry(r.date).or_default() += 1 }
    let most = count.values().copied().max().unwrap_or(0);
    let mut dates: Vec<NaiveDate> = count.keys().copied().filter(|d| d.month() == 12 && d.year() >= 2016).collect();
    if let Some(last) = count.iter().rev().find(|(_, n)| **n * 2 >= most).map(|(d, _)| *d) {
        if !dates.contains(&last) { dates.push(last) }
    }
    dates
}

/// The rows a fold's trees train on and the ones they value, for a test
/// date and a window.
fn split<'a>(rows: &'a [Row], date: NaiveDate, months: u32, fold: usize) -> (Vec<&'a Row>, Vec<&'a Row>) {
    let from = date - Months::new(months);
    let train = rows.iter().filter(|r| r.fold != fold && r.date <= date && (r.date > from || r.date == date) && r.log_pb.is_finite()).collect();
    let test = rows.iter().filter(|r| r.fold == fold && r.date == date).collect();
    (train, test)
}

fn stem(window: &str, date: NaiveDate, fold: usize) -> String {
    format!("{}-{}-{}", window, date, fold)
}

/// The train and test tables for Create ML: the industry as a category,
/// missing inputs empty; the test table in the order its predictions come
/// back.
fn write_splits(rows: &[Row], dir: &str) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(dir)?;
    let cell = |v: f64| if v.is_finite() { v.to_string() } else { String::new() };
    let mut n = 0;
    for date in test_dates(rows) {
        for (window, months) in WINDOWS {
            for fold in 0..FOLDS {
                let (train, test) = split(rows, date, *months, fold);
                for (part, set) in [("train", &train), ("test", &test)] {
                    let mut w = csv::Writer::from_path(format!("{}/{}-{}.csv", dir, stem(window, date, fold), part))?;
                    let mut header = vec!["ticker", "industry"];
                    header.extend(FEATURES);
                    header.push("log_pb");
                    w.write_record(&header)?;
                    for r in set.iter() {
                        let mut rec = vec![r.ticker.clone(), r.industry.clone()];
                        rec.extend(r.x.iter().map(|v| cell(*v)));
                        rec.push(cell(r.log_pb));
                        w.write_record(&rec)?;
                    }
                    w.flush()?;
                }
                n += 1;
            }
        }
    }
    eprintln!("{} splits written to {}", n, dir);
    Ok(())
}

/// A row's inputs for forust: the industry's two digits first, then FEATURES.
fn forust_x(rows: &[&Row]) -> Vec<f64> {
    // Column-major: each feature's column in turn.
    let mut data = Vec::with_capacity(rows.len() * (FEATURES.len() + 1));
    data.extend(rows.iter().map(|r| r.industry.trim_start_matches("sic").parse::<f64>().unwrap_or(f64::NAN)));
    for j in 0..FEATURES.len() {
        data.extend(rows.iter().map(|r| r.x[j]));
    }
    data
}

fn forust() -> GradientBooster {
    GradientBooster::default()
        .set_objective_type(ObjectiveType::SquaredLoss)
        .set_iterations(300)
        .set_learning_rate(0.1)
        .set_max_depth(5)
        .set_min_leaf_weight(1.0)
        .set_initialize_base_score(true)
        .set_seed(42)
}

/// A score as table cells: the typical error and R².
fn cells(s: Option<Score>) -> String {
    s.map(|s| format!("{:.2}× | {:.2}", s.typical, s.r2)).unwrap_or_else(|| "– | –".into())
}

/// A tree's value for a company (log price-to-book `p`), under its
/// learner, and again under "… on industry_pe's" where industry_pe valued
/// it too: the companies with positive earnings and three peers, an easier
/// set, so the two compare on the same companies.
fn push(values: &mut BTreeMap<(String, NaiveDate), Vec<(f64, f64, f64)>>, learner: String, date: NaiveDate, r: &Row, p: f64) {
    let v = (r.market_value, r.book * p.exp(), r.book);
    if r.models.iter().any(|(m, v)| m == "industry_pe" && v.is_some()) {
        values.entry((format!("{} (industry_pe's companies)", learner), date)).or_default().push(v);
    }
    values.entry((learner, date)).or_default().push(v);
}

fn bench(rows: &[Row], dir: &str) -> Result<(), Box<dyn Error>> {
    let dates = test_dates(rows);
    // (market value, predicted value, book) by learner, by date.
    let mut values: BTreeMap<(String, NaiveDate), Vec<(f64, f64, f64)>> = BTreeMap::new();
    let mut seconds: BTreeMap<String, f64> = BTreeMap::new();
    let mut missing_createml = 0;
    for &date in &dates {
        for (window, months) in WINDOWS {
            for fold in 0..FOLDS {
                let (train, test) = split(rows, date, *months, fold);
                if train.len() < 50 || test.is_empty() { continue }
                let x = forust_x(&train);
                let y: Vec<f64> = train.iter().map(|r| r.log_pb).collect();
                let mut model = forust();
                let start = Instant::now();
                model.fit_unweighted(&Matrix::new(&x, train.len(), FEATURES.len() + 1), &y, None)?;
                *seconds.entry(format!("forust {}", window)).or_default() += start.elapsed().as_secs_f64();
                let tx = forust_x(&test);
                let predicted = model.predict(&Matrix::new(&tx, test.len(), FEATURES.len() + 1), true);
                for (r, p) in test.iter().zip(&predicted) {
                    push(&mut values, format!("forust, {}", window), date, r, *p);
                }
                // Create ML's, in the test table's order, where trees.swift
                // has written them.
                let path = format!("{}/{}-predictions.csv", dir, stem(window, date, fold));
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let predicted: Vec<f64> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
                        if predicted.len() != test.len() {
                            return Err(format!("{}: {} predictions for {} companies", path, predicted.len(), test.len()).into());
                        }
                        for (r, p) in test.iter().zip(&predicted) {
                            push(&mut values, format!("Create ML, {}", window), date, r, *p);
                        }
                    }
                    Err(_) => missing_createml += 1,
                }
            }
        }
        // The valuation models' own out-of-fold values that date.
        for r in rows.iter().filter(|r| r.date == date) {
            for (m, v) in &r.models {
                if let Some(v) = v {
                    values.entry((m.clone(), date)).or_default().push((r.market_value, *v, r.book));
                }
            }
        }
    }
    if missing_createml > 0 {
        eprintln!("{} splits without Create ML's predictions (run trees.swift)", missing_createml);
    }
    let learners: Vec<String> = {
        let mut l: Vec<String> = values.keys().map(|(l, _)| l.clone()).collect();
        l.dedup();
        // Pooled typical error, best first.
        let pooled = |name: &str| valuation::score(&values.iter().filter(|((l, _), _)| l == name).flat_map(|(_, v)| v.clone()).collect::<Vec<_>>());
        l.sort_by(|a, b| pooled(a).map(|s| s.typical).unwrap_or(f64::MAX).total_cmp(&pooled(b).map(|s| s.typical).unwrap_or(f64::MAX)));
        l
    };
    println!("| Model | Values | Typical error | R² | Latest date: typical | R² |\n| --- | --- | --- | --- | --- | --- |");
    let last = *dates.last().unwrap();
    for l in &learners {
        let pooled: Vec<(f64, f64, f64)> = values.iter().filter(|((n, _), _)| n == l).flat_map(|(_, v)| v.clone()).collect();
        let latest = values.get(&(l.clone(), last)).and_then(|v| valuation::score(v));
        println!("| {} | {} | {} | {} |", l, pooled.len(), cells(valuation::score(&pooled)), cells(latest));
    }
    println!("\nTest dates: {}.", dates.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", "));
    println!("\nTraining time, all {} fits of each:\n", dates.len() * FOLDS);
    for (k, s) in &seconds { println!("- {}: {:.1} s", k, s) }
    if let Ok(t) = std::fs::read_to_string(format!("{}/createml-seconds.txt", dir)) {
        for l in t.lines() { println!("- Create ML {}", l) }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, csv, dir] = args.as_slice() else {
        return Err("usage: trees split|bench FEATURES.csv DIR".into());
    };
    let rows = read(csv)?;
    eprintln!("{} company-months", rows.len());
    match mode.as_str() {
        "split" => write_splits(&rows, dir),
        "bench" => bench(&rows, dir),
        _ => Err("usage: trees split|bench FEATURES.csv DIR".into()),
    }
}
