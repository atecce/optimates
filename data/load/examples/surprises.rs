//! Would an alert have earned its place? A backtest of the rule before any
//! alert exists: each month from 2017, the conditional factor model
//! (load's factors panel, 34 characteristics, three factors, refitted each
//! January on every month before) expects each company's excess return
//! over the next month; the surprise is what happened less that, over the
//! company's own usual surprise (the spread of its last 36, 24 at least).
//! A month's alerts are its largest surprises past the threshold, among
//! the companies given (one ticker a line; every company without), at
//! most the budget.
//!
//!     load-valuation --export-features features.csv
//!     cargo run --release -p load --example surprises -- features.csv [--tickers FILE] [--threshold 3] [--budget 2]
//!
//! Prints each alert (the month the return was earned, the company, its
//! return, the model's expectation, the surprise in its own spreads), then
//! how often the rule fired.

use std::collections::{HashMap, HashSet};
use std::error::Error;

use backtest::ipca::{expected, fit, rank_scale, Month};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let path = args.first().ok_or("features.csv")?;
    let threshold: f64 = flag("--threshold").map(|v| v.parse()).transpose()?.unwrap_or(3.0);
    let budget: usize = flag("--budget").map(|v| v.parse()).transpose()?.unwrap_or(2);
    let only: Option<HashSet<String>> = flag("--tickers")
        .map(|f| std::fs::read_to_string(f).map(|s| s.lines().map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).collect()))
        .transpose()?;
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    // The months with next returns, each company with one.
    let panel: Vec<(String, Vec<String>, Month)> = load::factors::panel(&mut db, path, true)?.into_iter().filter_map(|pm| {
        let mut tickers = Vec::new();
        let (raw, r): (Vec<Vec<f64>>, Vec<f64>) = pm.raw.into_iter().zip(pm.ret).zip(pm.tickers)
            .filter_map(|((x, r), t)| { let r = r?; tickers.push(t); Some((x, r)) }).unzip();
        (raw.len() >= 50).then(|| (pm.month, tickers, Month { z: rank_scale(&raw), r }))
    }).collect();
    let mut history: HashMap<String, Vec<f64>> = HashMap::new();
    let mut fitted: Option<(String, Vec<Vec<f64>>, Vec<f64>)> = None;
    let (mut alerts, mut months, mut eligible) = (0usize, 0usize, 0usize);
    let mut quiet = 0usize;
    let mut by_year: std::collections::BTreeMap<String, usize> = Default::default();
    println!("{:<8} {:<7} {:>9} {:>9} {:>9}", "month", "company", "return", "expected", "surprise");
    for (i, (m, tickers, month)) in panel.iter().enumerate() {
        if m.as_str() < "2016-01" { continue }
        let year = &m[..4];
        if fitted.as_ref().is_none_or(|(y, _, _)| y != year) {
            let train: Vec<Month> = panel[..i].iter().map(|p| p.2.clone()).collect();
            let Some(f) = fit(&train, 3, 100) else { continue };
            let k = f.factors[0].len();
            let lambda: Vec<f64> = (0..k).map(|c| f.factors.iter().map(|x| x[c]).sum::<f64>() / f.factors.len() as f64).collect();
            fitted = Some((year.to_string(), f.gamma, lambda));
        }
        let (_, gamma, lambda) = fitted.as_ref().unwrap();
        // The return was earned over the month after the characteristics'.
        let earned = next_month(m);
        let mut candidates: Vec<(f64, &str, f64, f64)> = Vec::new();
        for ((t, z), r) in tickers.iter().zip(&month.z).zip(&month.r) {
            let e = expected(gamma, z, lambda);
            let h = history.entry(t.clone()).or_default();
            if h.len() >= 24 && only.as_ref().is_none_or(|s| s.contains(t)) && m.as_str() >= "2017-01" {
                let recent = &h[h.len().saturating_sub(36)..];
                let mean = recent.iter().sum::<f64>() / recent.len() as f64;
                let sd = (recent.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (recent.len() - 1) as f64).sqrt();
                if sd > 0.0 { candidates.push(((r - e) / sd, t, *r, e)) }
            }
            h.push(r - e);
        }
        if m.as_str() < "2017-01" || candidates.is_empty() { continue }
        months += 1;
        eligible += candidates.len();
        candidates.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        let fired: Vec<_> = candidates.iter().filter(|c| c.0.abs() >= threshold).take(budget).collect();
        if fired.is_empty() { quiet += 1 }
        for (s, t, r, e) in fired {
            println!("{:<8} {:<7} {:>+8.1}% {:>+8.1}% {:>+8.1}σ", earned, t, 100.0 * r, 100.0 * e, s);
            alerts += 1;
            *by_year.entry(earned[..4].to_string()).or_default() += 1;
        }
    }
    println!();
    println!("{} alerts in {} months ({:.1} a month), {} months quiet; {:.0} companies watched a month; threshold {}σ, at most {} a month",
             alerts, months, alerts as f64 / months.max(1) as f64, quiet, eligible as f64 / months.max(1) as f64, threshold, budget);
    println!("by year: {}", by_year.iter().map(|(y, n)| format!("{} {}", y, n)).collect::<Vec<_>>().join(", "));
    Ok(())
}

fn next_month(m: &str) -> String {
    let (y, mo): (i32, u32) = (m[..4].parse().unwrap(), m[5..7].parse().unwrap());
    if mo == 12 { format!("{}-01", y + 1) } else { format!("{}-{:02}", y, mo + 1) }
}
