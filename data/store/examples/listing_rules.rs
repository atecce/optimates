//! equities::listing's rules against the Postgres functions and views they
//! replace, for every listing: the reporting and market currencies, the
//! flow period (auto, and each period asked for), and fact_first and
//! fact_latest, from the raw rows (fact joined with filing). Prints each
//! disagreement and a count; none means the rules can take the SQL's place.
//! The views are read once each, streamed in the order the rows are, and
//! the rules choose issuer by issuer as they pass (choose_sorted): a few
//! scans of the table, not one per listing.
//!
//!     cargo run --release -p store --example listing_rules [-- TICKER ...]

use std::error::Error;

use equities::listing::{choose_sorted, flow_period, most_common, Report, Source, Vintage};
use postgres::fallible_iterator::FallibleIterator;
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

        checked += 1;
        if checked % 100 == 0 { eprintln!("{} of {} listings", checked, tickers.len()) }
    }

    // First and latest reports, every issuer at once. The views count
    // every source; given the same rows, the rules must choose the same.
    const KEY: &str = "issuer_id, item, period, period_end, currency";
    for (vintage, view) in [(Vintage::First, "fact_first"), (Vintage::Latest, "fact_latest")] {
        let mut raw_db = Client::connect(&store::default_url(), NoTls)?;
        let mut view_db = Client::connect(&store::default_url(), NoTls)?;
        let mut raw = raw_db.query_raw(
            &format!("SELECT f.issuer_id, f.item, f.period, f.period_end, f.currency, f.value, g.filed_at, g.accession
                      FROM fact f JOIN filing g USING (accession) ORDER BY {}", KEY.replace("issuer_id", "f.issuer_id")),
            std::iter::empty::<i64>())?;
        let mut sql = view_db.query_raw(
            &format!("SELECT {}, accession FROM {} ORDER BY {}", KEY, view, KEY), std::iter::empty::<i64>())?;
        let (mut values, mut issuer, mut group): (usize, Option<i32>, Vec<Report>) = (0, None, Vec::new());
        let mut compare = |group: Vec<Report>, issuer: i32, sql: &mut postgres::RowIter| -> Result<(), Box<dyn Error>> {
            for r in choose_sorted(group, vintage) {
                values += 1;
                let s = sql.next()?.ok_or("the view ended early")?;
                let key = (s.get::<_, i32>(0), s.get::<_, String>(1), s.get::<_, String>(2), s.get::<_, chrono::NaiveDate>(3), s.get::<_, String>(4));
                let ours = (issuer, r.item.clone(), r.period.clone(), r.period_end, r.currency.clone());
                let theirs: String = s.get(5);
                if key != ours || theirs != r.accession { differ(view, &format!("issuer {}", issuer), format!("{:?} {}", ours, r.accession), format!("{:?} {}", key, theirs)) }
            }
            Ok(())
        };
        while let Some(row) = raw.next()? {
            let id: i32 = row.get(0);
            if issuer != Some(id) {
                if let Some(prev) = issuer { compare(std::mem::take(&mut group), prev, &mut sql)? }
                issuer = Some(id);
            }
            group.push(Report { item: row.get(1), period: row.get(2), period_end: row.get(3), currency: row.get(4),
                                value: row.get(5), filed_at: row.get(6), accession: row.get(7) });
        }
        if let Some(prev) = issuer { compare(std::mem::take(&mut group), prev, &mut sql)? }
        if sql.next()?.is_some() { differ(view, "all", "ended".into(), "has more values".into()) }
        eprintln!("{}: {} values compared", view, values);
    }
    println!("{} listings checked, {} disagreements", checked, wrong);
    Ok(())
}
