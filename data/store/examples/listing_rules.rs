//! equities::listing's rules against the Postgres functions and views they
//! replace, for every listing: the reporting and market currencies, the
//! flow period (auto, and each period asked for), and fact_first and
//! fact_latest, from the raw rows (fact joined with filing). Prints each
//! disagreement and a count; none means the rules can take the SQL's place.
//!
//!     cargo run --release -p store --example listing_rules [-- TICKER ...]

use std::collections::HashMap;
use std::error::Error;

use equities::listing::{choose, flow_period, most_common, Report, Source, Vintage};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&store::default_url(), NoTls)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tickers: Vec<String> = if args.is_empty() {
        db.query("SELECT ticker FROM listing ORDER BY ticker", &[])?.iter().map(|r| r.get(0)).collect()
    } else { args };
    let (mut checked, mut wrong) = (0, 0);
    let mut differ = |what: &str, ticker: &str, rust: String, sql: String| {
        if rust != sql { wrong += 1; println!("{} {}: rust {} sql {}", ticker, what, rust, sql) }
    };
    for t in &tickers {
        let source = Source::of(t);
        let rows = db.query(
            "SELECT f.item, f.period, f.period_end, f.currency, f.value, g.filed_at, g.accession
             FROM listing l JOIN fact f USING (issuer_id) JOIN filing g USING (accession)
             WHERE l.ticker = $1 AND g.source = $2", &[t, &source.name()])?;
        let reports: Vec<Report> = rows.iter().map(|r| Report {
            item: r.get(0), period: r.get(1), period_end: r.get(2), currency: r.get(3),
            value: r.get(4), filed_at: r.get(5), accession: r.get(6),
        }).collect();

        // Currencies.
        let reporting = most_common(reports.iter().map(|r| r.currency.as_str()));
        let sql: Option<String> = db.query_one("SELECT reporting_currency($1)", &[t])?.get(0);
        differ("reporting currency", t, format!("{:?}", reporting), format!("{:?}", sql));
        let market: Vec<String> = db.query("SELECT currency FROM market WHERE ticker = $1", &[t])?.iter().map(|r| r.get(0)).collect();
        let sql: Option<String> = db.query_one("SELECT market_currency($1)", &[t])?.get(0);
        differ("market currency", t, format!("{:?}", most_common(market.iter().map(String::as_str))), format!("{:?}", sql));

        // Flow periods.
        let mut revenue: Vec<&str> = reports.iter().filter(|r| r.item == "Revenue").map(|r| r.period.as_str()).collect();
        revenue.sort();
        revenue.dedup();
        for requested in [None, Some("auto"), Some("3m"), Some("6m"), Some("9m"), Some("12m")] {
            let sql: String = db.query_one("SELECT flow_period($1, $2)", &[t, &requested])?.get(0);
            differ(&format!("flow period {:?}", requested), t, flow_period(requested, &revenue).to_string(), sql);
        }

        // First and latest reports: the views count every source; the
        // rules, given the same rows, must choose the same values.
        let all = db.query(
            "SELECT f.item, f.period, f.period_end, f.currency, f.value, g.filed_at, g.accession
             FROM listing l JOIN fact f USING (issuer_id) JOIN filing g USING (accession)
             WHERE l.ticker = $1", &[t])?;
        let all: Vec<Report> = all.iter().map(|r| Report {
            item: r.get(0), period: r.get(1), period_end: r.get(2), currency: r.get(3),
            value: r.get(4), filed_at: r.get(5), accession: r.get(6),
        }).collect();
        for (vintage, view) in [(Vintage::First, "fact_first"), (Vintage::Latest, "fact_latest")] {
            let sql: HashMap<(String, String, chrono::NaiveDate, String), String> = db.query(
                &format!("SELECT v.item, v.period, v.period_end, v.currency, v.accession FROM {} v JOIN listing l USING (issuer_id) WHERE l.ticker = $1", view), &[t])?
                .iter().map(|r| ((r.get(0), r.get(1), r.get(2), r.get(3)), r.get(4))).collect();
            let rust = choose(all.clone(), vintage);
            if rust.len() != sql.len() { differ(view, t, format!("{} values", rust.len()), format!("{} values", sql.len())) }
            for r in rust {
                let key = (r.item.clone(), r.period.clone(), r.period_end, r.currency.clone());
                let s = sql.get(&key).cloned().unwrap_or_default();
                if s != r.accession { differ(&format!("{} {:?}", view, key), t, r.accession, s) }
            }
        }
        checked += 1;
    }
    println!("{} listings checked, {} disagreements", checked, wrong);
    Ok(())
}
