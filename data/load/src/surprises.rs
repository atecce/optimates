//! A company's own daily move, the market taken out: its return less what
//! its beta on the market (fitted on the year before, 150 days at least)
//! makes of the market's return that day, over the spread of those own
//! moves that year. The market is every company's return in the store that
//! day, weighted by the day before's market value. Read by load-surprises
//! (each night, the companies held) and examples/surprises (the backtest).
//!
//! Daily returns: Stooq's adjusted closes where they reach (stooq_day),
//! the market table's closes after; those aren't adjusted for splits, so a
//! day whose close moved by a split's ratio (2:1, 3:2, 1:10…) is left out
//! rather than read as a crash or a leap.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use chrono::NaiveDate;
use postgres::Client;

/// Days of history a beta and a spread are fitted on, and the fewest.
pub const WINDOW: usize = 252;
pub const FEWEST: usize = 150;

pub struct Daily {
    /// Each company's returns by day.
    pub returns: HashMap<String, BTreeMap<NaiveDate, f64>>,
    /// The market's, by day.
    pub market: BTreeMap<NaiveDate, f64>,
}

/// Does a close's ratio to the one before look like a split's?
fn split_like(ratio: f64) -> bool {
    let near = |x: f64| (ratio / x - 1.0).abs() < 0.03;
    (2..=50).any(|n| near(n as f64) || near(1.0 / n as f64)) || [1.5, 2.0 / 3.0, 1.25, 0.8].iter().any(|x| near(*x))
}

/// Every company's daily returns since `since`, and the market's.
pub fn daily(db: &mut Client, since: NaiveDate) -> Result<Daily, Box<dyn Error>> {
    let mut closes: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    for r in db.query("SELECT symbol, date, close FROM stooq_day WHERE date >= $1 AND close > 0", &[&since])? {
        closes.entry(r.get(0)).or_default().insert(r.get(1), r.get(2));
    }
    let mut returns: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    for (t, c) in &closes {
        let out = returns.entry(t.clone()).or_default();
        for ((_, a), (d, b)) in c.iter().zip(c.iter().skip(1)) { out.insert(*d, b / a - 1.0); }
    }
    // After Stooq's last day, the market table's closes, splits left out;
    // and every day's market values, for the market's weights.
    let mut caps: BTreeMap<NaiveDate, HashMap<String, f64>> = BTreeMap::new();
    let mut table: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    for r in db.query("SELECT ticker, date, close, market_cap FROM market WHERE date >= $1 AND currency = 'USD' AND close > 0", &[&since])? {
        let (t, d): (String, NaiveDate) = (r.get(0), r.get(1));
        if let Some(cap) = r.get::<_, Option<f64>>(3) { caps.entry(d).or_default().insert(t.clone(), cap); }
        table.entry(t).or_default().insert(d, r.get(2));
    }
    for (t, c) in &table {
        let last_stooq = closes.get(t).and_then(|s| s.keys().next_back().copied());
        let out = returns.entry(t.clone()).or_default();
        for ((_, a), (d, b)) in c.iter().zip(c.iter().skip(1)) {
            if last_stooq.is_some_and(|l| *d <= l) { continue }
            let ratio = b / a;
            if !split_like(ratio) { out.insert(*d, ratio - 1.0); }
        }
    }
    // The market: each day's returns weighted by the day before's values.
    let mut market = BTreeMap::new();
    let days: Vec<NaiveDate> = caps.keys().copied().collect();
    for w in days.windows(2) {
        let (before, day) = (w[0], w[1]);
        let (mut sum, mut weight) = (0.0, 0.0);
        for (t, cap) in &caps[&before] {
            if let Some(r) = returns.get(t).and_then(|x| x.get(&day)) {
                if r.abs() < 0.5 { sum += cap * r; weight += cap; }
            }
        }
        if weight > 0.0 { market.insert(day, sum / weight); }
    }
    Ok(Daily { returns, market })
}

/// A company's own move on `day` in its usual spreads, with the move, and
/// the part the market explains; None without enough history.
pub struct Surprise {
    pub surprise: f64,
    pub own: f64,
    pub total: f64,
    pub market_part: f64,
    pub beta: f64,
}

pub fn surprise(returns: &BTreeMap<NaiveDate, f64>, market: &BTreeMap<NaiveDate, f64>, day: NaiveDate) -> Option<Surprise> {
    let total = *returns.get(&day)?;
    let m_today = *market.get(&day)?;
    let pairs: Vec<(f64, f64)> = returns.range(..day).rev().filter_map(|(d, r)| Some((*market.get(d)?, *r))).take(WINDOW).collect();
    if pairs.len() < FEWEST { return None }
    let n = pairs.len() as f64;
    let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f64>() / n, pairs.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = pairs.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= 0.0 { return None }
    let beta = pairs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx;
    let alpha = my - beta * mx;
    let resid: Vec<f64> = pairs.iter().map(|p| p.1 - alpha - beta * p.0).collect();
    let sd = (resid.iter().map(|e| e * e).sum::<f64>() / (n - 2.0)).sqrt();
    if sd <= 0.0 { return None }
    let own = total - alpha - beta * m_today;
    Some(Surprise { surprise: own / sd, own, total, market_part: beta * m_today, beta })
}
