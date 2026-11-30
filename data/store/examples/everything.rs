//! Housing next to stocks, bonds and bills since 1870, in 18 countries: the
//! Jordà-Schularick-Taylor data ("The Rate of Return on Everything", 2019;
//! the macrohistory crate). Real returns: each year's nominal total return
//! deflated by that year's inflation.
//!
//! Per country, and pooled across them: mean, standard deviation and
//! compounded real return of each asset; housing's correlation with
//! equities; and housing over the long-term government yield (ltrate), the
//! nearest the data has to a mortgage rate.
//!
//!     cargo run --release -p store --example everything [FROM]   # 1870

use std::collections::BTreeMap;
use std::error::Error;

fn stats(v: &[f64]) -> (f64, f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let geo = (v.iter().map(|x| (1.0 + x).ln()).sum::<f64>() / n).exp() - 1.0;
    (mean, sd, geo)
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (stats(a).0, stats(b).0);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    cov / (va * vb).sqrt()
}

/// A country's (or all countries') real returns, the years all four assets
/// have one.
#[derive(Default)]
struct Returns { housing: Vec<f64>, equity: Vec<f64>, bonds: Vec<f64>, bills: Vec<f64>, over_lt: Vec<f64>, first: i32, last: i32 }

impl Returns {
    fn push(&mut self, year: i32, h: f64, e: f64, b: f64, s: f64, over: Option<f64>) {
        if self.housing.is_empty() { self.first = year }
        self.last = self.last.max(year);
        self.first = self.first.min(year);
        self.housing.push(h); self.equity.push(e); self.bonds.push(b); self.bills.push(s);
        if let Some(o) = over { self.over_lt.push(o) }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let from: i32 = std::env::args().nth(1).map(|a| a.parse()).transpose()?.unwrap_or(1870);
    let mut years = macrohistory::read()?;
    years.sort_by(|a, b| (&a.iso, a.year).cmp(&(&b.iso, b.year)));

    let mut countries: BTreeMap<String, Returns> = BTreeMap::new();
    let mut all = Returns::default();
    for w in years.windows(2) {
        let (prev, y) = (&w[0], &w[1]);
        if prev.iso != y.iso || prev.year + 1 != y.year || y.year < from { continue }
        let (Some(c0), Some(c1)) = (prev.get("cpi"), y.get("cpi")) else { continue };
        let inflation = c1 / c0 - 1.0;
        let real = |nominal: f64| (1.0 + nominal) / (1.0 + inflation) - 1.0;
        let (Some(h), Some(e), Some(b), Some(s)) = (y.get("housing_tr"), y.get("eq_tr"), y.get("bond_tr"), y.get("bill_rate")) else { continue };
        // Nominal housing over the long-term yield at the year's start.
        let over = prev.get("ltrate").map(|lt| h - lt / 100.0);
        let c = countries.entry(y.country.clone()).or_default();
        c.push(y.year, real(h), real(e), real(b), real(s), over);
        all.push(y.year, real(h), real(e), real(b), real(s), over);
    }

    println!("Real returns a year (Jordà-Schularick-Taylor R6), from {}: mean / sd / compounded\n", from);
    println!("{:<14} {:>9}  {:>22}  {:>22}  {:>22}  {:>6}  {:>6}  {:>8}", "", "years",
        "housing", "equities", "bonds", "bills", "corr", "h − lt");
    let line = |name: &str, r: &Returns| {
        let f = |v: &[f64]| { let (m, s, g) = stats(v); format!("{:5.1}% {:5.1}% {:5.1}%", 100.0 * m, 100.0 * s, 100.0 * g) };
        println!("{:<14} {}–{}  {}  {}  {}  {:5.1}%  {:+6.2}  {:+7.1}%", name, r.first, r.last,
            f(&r.housing), f(&r.equity), f(&r.bonds), 100.0 * stats(&r.bills).0,
            correlation(&r.housing, &r.equity), 100.0 * stats(&r.over_lt).0);
    };
    for (name, r) in &countries {
        if r.housing.len() >= 10 { line(name, r) }
    }
    println!();
    line("all, pooled", &all);
    println!("\nh − lt: housing's nominal total return over the long-term government yield at the year's start.");
    Ok(())
}
