//! Would an alert have earned its place? A backtest of load-surprises'
//! rule before any alert is sent: each day from 2019, each company given
//! (one ticker a line; every company without), its own move with the
//! market taken out (load's surprises), in its usual spreads. Played as it
//! would run: each night the day's largest past the threshold, one a
//! company a month, until the month's budget is spent.
//!
//!     cargo run --release -p load --example surprises -- [--tickers FILE] [--threshold 6] [--budget 2] [--list]
//!
//! Prints how often it fires at each threshold given (comma-separated),
//! and with --list, each alert.

use std::collections::{BTreeMap, HashSet};
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let thresholds: Vec<f64> = flag("--threshold").unwrap_or("6".into()).split(',').map(|v| v.parse()).collect::<Result<_, _>>()?;
    let budget: usize = flag("--budget").map(|v| v.parse()).transpose()?.unwrap_or(2);
    let list = args.iter().any(|a| a == "--list");
    let only: Option<HashSet<String>> = flag("--tickers")
        .map(|f| std::fs::read_to_string(f).map(|s| s.lines().map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).collect()))
        .transpose()?;
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let daily = load::surprises::daily(&mut db, NaiveDate::from_ymd_opt(2017, 6, 1).unwrap())?;
    let start = NaiveDate::from_ymd_opt(2019, 1, 1).unwrap();
    // Every day's surprises, once.
    let mut by_day: BTreeMap<NaiveDate, Vec<(f64, String, f64, f64)>> = BTreeMap::new();
    for (t, rets) in &daily.returns {
        if only.as_ref().is_some_and(|s| !s.contains(t)) { continue }
        for day in rets.range(start..).map(|(d, _)| *d) {
            if let Some(s) = load::surprises::surprise(rets, &daily.market, day) {
                by_day.entry(day).or_default().push((s.surprise, t.clone(), s.total, s.market_part));
            }
        }
    }
    let watched = by_day.values().map(|v| v.len()).max().unwrap_or(0);
    let months: usize = { let mut m: Vec<(i32, u32)> = by_day.keys().map(|d| (d.year(), d.month())).collect(); m.dedup(); m.len() };
    println!("{} trading days from {}, up to {} companies a day, {} months", by_day.len(), start, watched, months);
    for th in &thresholds {
        let (mut alerts, mut spent_months) = (0usize, 0usize);
        let mut month = (0, 0);
        let mut this_month: Vec<String> = Vec::new();
        let mut by_year: BTreeMap<i32, usize> = BTreeMap::new();
        let mut lines = Vec::new();
        for (day, cands) in &by_day {
            if (day.year(), day.month()) != month { month = (day.year(), day.month()); this_month.clear(); }
            let mut c: Vec<_> = cands.iter().filter(|c| c.0.abs() >= *th && !this_month.contains(&c.1)).collect();
            c.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
            for (s, t, total, market_part) in c {
                if this_month.len() >= budget { break }
                this_month.push(t.clone());
                alerts += 1;
                *by_year.entry(day.year()).or_default() += 1;
                if this_month.len() == budget { spent_months += 1 }
                lines.push(format!("{}  {:<6} {:>+7.1}%  market's part {:>+5.1}%  {:>+5.1}×", day, t, 100.0 * total, 100.0 * market_part, s));
            }
        }
        println!("{:>4}×: {} alerts ({:.2} a month), budget spent in {} months; by year: {}", th, alerts, alerts as f64 / months.max(1) as f64, spent_months,
                 by_year.iter().map(|(y, n)| format!("{} {}", y, n)).collect::<Vec<_>>().join(", "));
        if list { for l in lines { println!("  {}", l) } }
    }
    Ok(())
}
