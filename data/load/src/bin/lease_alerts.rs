//! Alerts on short leases, after each weekly reading (pub.atec.leases):
//! pushed to the owner's phone and watch through CloudKit (an Alert record,
//! which the app's subscription turns into a notification).
//!
//! - The premium shrank: the median 3-month premium over the same unit's
//!   12-month rent (unfurnished, each unit once, moving in soonest) in a
//!   state fell a point or more from the reading before.
//! - No premium: 3-month leases quoted at no more than their 12-month rent
//!   that the reading before didn't have, the cheapest named.
//!
//! Each alert is named for its state, reading and kind, so it's sent once.
//!
//!     lease-alerts [--state CA] [--environment development] [--dry-run]
//!
//! Development by default: the app reads it, TestFlight builds included
//! (Optimates.entitlements), until it moves to Production.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use chrono::NaiveDate;
use equities::leases::median;
use postgres::{Client, NoTls};

/// One unit's 3-month quote against its 12-month quote, moving in soonest.
#[derive(Clone)]
struct Short {
    key: (String, String),
    name: String,
    city: String,
    bedrooms: i32,
    price: f64,
    year: f64,
    url: String,
}

fn shorts(db: &mut Client, state: &str, snapshot: NaiveDate) -> Result<Vec<Short>, postgres::Error> {
    Ok(db.query(
        "SELECT DISTINCT ON (q.url, q.unit) q.source, q.url, q.unit, p.name, p.city, q.bedrooms, q.price, y.price
         FROM lease_quote q JOIN lease_property p USING (source, url)
         JOIN lease_quote y ON y.source = q.source AND y.url = q.url AND y.snapshot = q.snapshot AND y.unit = q.unit
              AND y.available = q.available AND y.furnished = q.furnished AND y.months = 12
         WHERE p.state = $1 AND q.snapshot = $2 AND q.months = 3 AND NOT q.furnished
         ORDER BY q.url, q.unit, q.available", &[&state, &snapshot])?
        .iter().map(|r| {
            let (source, url, unit): (String, String, String) = (r.get(0), r.get(1), r.get(2));
            let link = match source.as_str() {
                "avb" => format!("{}apartment/{}/", url, unit),
                "udr" => format!("{}apartments-pricing/", url),
                "ess" => format!("{}floor-plans-and-pricing", url),
                _ => url.clone(),
            };
            Short { key: (url, unit), name: r.get(3), city: r.get(4), bedrooms: r.get(5), price: r.get(6), year: r.get(7), url: link }
        }).collect())
}

fn premium(s: &Short) -> f64 { s.price / s.year - 1.0 }

fn describe(s: &Short) -> String {
    format!("{} ({}), {}: ${:.0}", s.name, s.city, if s.bedrooms == 0 { "studio".into() } else { format!("{} bed", s.bedrooms) }, s.price)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let state = flag("--state").unwrap_or_else(|| "CA".into());
    let environment = flag("--environment").unwrap_or_else(|| "development".into());
    let dry = args.iter().any(|a| a == "--dry-run");
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let snapshots: Vec<NaiveDate> = db.query(
        "SELECT DISTINCT q.snapshot FROM lease_quote q JOIN lease_property p USING (source, url) WHERE p.state = $1 ORDER BY 1 DESC LIMIT 2",
        &[&state])?.iter().map(|r| r.get(0)).collect();
    let Some(&now) = snapshots.first() else { return Ok(()) };
    let current = shorts(&mut db, &state, now)?;
    let before = match snapshots.get(1) { Some(&d) => Some((d, shorts(&mut db, &state, d)?)), None => None };

    let mut alerts: Vec<(String, String, String, String, String)> = Vec::new();
    let med = |xs: &[Short]| median(xs.iter().map(premium).collect());
    // The premium shrank.
    if let (Some(m), Some((then, prev))) = (med(&current), before.as_ref()) {
        if let Some(p) = med(prev) {
            if m <= p - 0.01 && current.len() >= 20 {
                let cheapest = current.iter().min_by(|a, b| a.price.total_cmp(&b.price)).unwrap();
                alerts.push((
                    format!("leases/{}/{}/premium-shrank", state, now), "lease-premium".into(),
                    format!("Short leases got cheaper in {}", state),
                    format!("3 months now cost a median {:+.0}% over 12 (was {:+.0}% on {}), across {} units. Cheapest: {}.",
                            100.0 * m, 100.0 * p, then.format("%b %-d"), current.len(), describe(cheapest)),
                    cheapest.url.clone(),
                ));
            }
        }
    }
    // New 3-month leases at no premium.
    let had: BTreeSet<(String, String)> = before.as_ref().map(|(_, prev)| prev.iter().filter(|s| premium(s) <= 0.005).map(|s| s.key.clone()).collect()).unwrap_or_default();
    let mut free: Vec<&Short> = current.iter().filter(|s| premium(s) <= 0.005 && !had.contains(&s.key)).collect();
    free.sort_by(|a, b| a.price.total_cmp(&b.price));
    if !free.is_empty() {
        let top: Vec<String> = free.iter().take(3).map(|s| describe(s)).collect();
        alerts.push((
            format!("leases/{}/{}/no-premium", state, now), "lease-no-premium".into(),
            format!("{} 3-month lease{} at the 12-month rent", free.len(), if free.len() == 1 { "" } else { "s" }),
            format!("New in {} this week: {}.", state, top.join("; ")),
            free[0].url.clone(),
        ));
    }
    let by_kind: BTreeMap<&str, usize> = alerts.iter().fold(BTreeMap::new(), |mut m, a| { *m.entry(a.1.as_str()).or_default() += 1; m });
    eprintln!("{} {}: {} units at 3 months, median {:+.1}%; alerts {:?}", state, now, current.len(),
              100.0 * med(&current).unwrap_or(f64::NAN), by_kind);
    if dry {
        for a in &alerts { println!("{}\n  {}\n  {}\n  {}", a.0, a.2, a.3, a.4) }
        return Ok(());
    }
    let ck = cloudkit::Client::from_keybase(&environment)?;
    for (name, kind, title, body, url) in alerts {
        let sent = ck.alert(&name, &kind, &title, &body, &url)?;
        eprintln!("{}: {}", name, if sent { "sent" } else { "already sent" });
    }
    Ok(())
}
