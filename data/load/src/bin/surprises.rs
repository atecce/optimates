//! Surprises worth a glance: each company held (the latest holdings), its
//! own move on the latest day, the market taken out (load's surprises: its
//! return less its beta times the market's, in its usual spreads). A move
//! past the threshold is recorded in surprise_alert, the largest first,
//! one a company a month and at most the budget a month: few, so each is
//! worth looking at. Nothing is sent from here. The rule's backtest is
//! examples/surprises (at 10× and two a month, about one alert a month).
//!
//!     load-surprises [--threshold 10] [--budget 2] [--apns DIR] [--preview]
//!
//! --apns DIR writes each one found as a notification payload
//! (DIR/TICKER.apns) for a simulator (xcrun simctl push); --preview writes
//! the day's largest there even under the threshold, and records nothing.

use std::error::Error;

use chrono::{Datelike, Duration, NaiveDate};
use load::surprises::{daily, surprise, Surprise};
use postgres::{Client, NoTls};

/// The watch app's, for a simulator's push.
const WATCH_BUNDLE: &str = "pub.atec.optimates.watchkitapp";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let threshold: f64 = flag("--threshold").map(|v| v.parse()).transpose()?.unwrap_or(10.0);
    let budget: usize = flag("--budget").map(|v| v.parse()).transpose()?.unwrap_or(2);
    let apns = flag("--apns");
    let preview = args.iter().any(|a| a == "--preview");
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? { eprintln!("applied {}", m) }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let held: Vec<String> = db.query(
        "SELECT DISTINCT upper(coalesce(s.underlying, s.ticker)) FROM portfolio_holding h JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND h.quantity > 0", &[])?.iter().map(|r| r.get(0)).collect();
    let Some(day) = db.query_one("SELECT max(date) FROM market", &[])?.get::<_, Option<NaiveDate>>(0) else { return Ok(()) };
    let data = daily(&mut db, day - Duration::days(450))?;
    let mut found: Vec<(String, Surprise)> = held.iter()
        .filter_map(|t| Some((t.clone(), surprise(data.returns.get(t)?, &data.market, day)?)))
        .collect();
    found.sort_by(|a, b| b.1.surprise.abs().total_cmp(&a.1.surprise.abs()));
    eprintln!("{}: {} held companies measured; largest: {}", day, found.len(),
              found.iter().take(3).map(|(t, s)| format!("{} {:+.1}×", t, s.surprise)).collect::<Vec<_>>().join(", "));
    if preview {
        if let (Some(dir), Some(top)) = (&apns, found.first()) { write_apns(dir, day, top)? }
        return Ok(());
    }
    // The month's budget, less what's been found already; one a company.
    let month_start = NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap();
    let already: Vec<String> = db.query("SELECT ticker FROM surprise_alert WHERE day >= $1", &[&month_start])?.iter().map(|r| r.get(0)).collect();
    let mut left = budget.saturating_sub(already.len());
    for f in found.iter().filter(|(t, s)| s.surprise.abs() >= threshold && !already.contains(t)) {
        if left == 0 { break }
        let (t, s) = f;
        let n = db.execute("INSERT INTO surprise_alert (day, ticker, day_return, market_part, beta, surprise) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
                           &[&day, t, &s.total, &s.market_part, &s.beta, &s.surprise])?;
        if n == 0 { continue }
        eprintln!("surprise: {} {:+.1}% on {}, the market's part {:+.1}%: {:+.1}× its usual", t, 100.0 * s.total, day, 100.0 * s.market_part, s.surprise);
        if let Some(dir) = &apns { write_apns(dir, day, f)? }
        left -= 1;
    }
    Ok(())
}

/// A notification payload for a simulator: the glance's title and body,
/// and the numbers for the watch's own view of it.
fn write_apns(dir: &str, day: NaiveDate, (ticker, s): &(String, Surprise)) -> Result<(), Box<dyn Error>> {
    let title = format!("{} {:+.1}% today", ticker, 100.0 * s.total);
    let body = format!("Its own move, the market taken out: {:+.1}%, {:.0}× its usual day.", 100.0 * s.own, s.surprise.abs());
    let json = serde_json::json!({
        "Simulator Target Bundle": WATCH_BUNDLE,
        "aps": { "alert": { "title": title, "body": body }, "category": "surprise", "sound": "default" },
        "ticker": ticker, "day": day.to_string(), "dayReturn": s.total, "marketPart": s.market_part, "beta": s.beta, "surprise": s.surprise,
    });
    std::fs::create_dir_all(dir)?;
    std::fs::write(format!("{}/{}.apns", dir, ticker), serde_json::to_string_pretty(&json)?)?;
    Ok(())
}
