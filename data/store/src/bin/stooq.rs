//! Stooq's bulk file into Postgres: each symbol's month-end prices
//! (adjusted for splits and dividends) and its span, matched to its EDGAR
//! filer by the SEC's ticker map.
//!
//!     store-stooq [PATH]      # default: stooq/cache/data (unzipped), or the zip
//!
//! The daily prices stay in the zip; the month-ends are what the valuation
//! and return tests use.

use std::collections::HashMap;
use std::error::Error;

use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from).unwrap_or_else(stooq::cache_path);
    let mut store = store::Store::connect(&store::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);

    // Ticker to CIK, from the SEC's map ("BRK-B" as Stooq writes it).
    let edgar = edgar::Cache::new(edgar::Cache::default_dir());
    let map: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(edgar.dir().join("company_tickers.json"))?)?;
    let mut ciks: HashMap<String, i64> = HashMap::new();
    for row in map.as_object().into_iter().flat_map(|m| m.values()) {
        if let (Some(cik), Some(t)) = (row["cik_str"].as_i64(), row["ticker"].as_str()) {
            ciks.insert(t.to_uppercase().replace('.', "-"), cik);
        }
    }

    let mut db = Client::connect(&store::default_url(), NoTls)?;
    let mut tx = db.transaction()?;
    tx.execute("DELETE FROM stooq_month", &[])?;
    tx.execute("DELETE FROM stooq_symbol", &[])?;
    let (mut symbols, mut months, mut matched) = (0, 0, 0);
    stooq::each(&path, |h| {
        let (Some(first), Some(last)) = (h.bars.first(), h.bars.last()) else { return };
        let cik = ciks.get(&h.symbol).copied();
        if cik.is_some() { matched += 1 }
        let ends = h.month_ends();
        let dates: Vec<chrono::NaiveDate> = ends.iter().map(|b| b.date).collect();
        let closes: Vec<f64> = ends.iter().map(|b| b.close).collect();
        let volumes: Vec<f64> = ends.iter().map(|b| b.volume).collect();
        let r = tx.execute("INSERT INTO stooq_symbol (symbol, grp, first_date, last_date, cik) VALUES ($1, $2, $3, $4, $5)
                            ON CONFLICT (symbol) DO NOTHING", &[&h.symbol, &h.group, &first.date, &last.date, &cik])
            .and_then(|_| tx.execute("INSERT INTO stooq_month (symbol, date, close, volume)
                                      SELECT $1, d, c, v FROM unnest($2::date[], $3::float8[], $4::float8[]) AS x(d, c, v)
                                      ON CONFLICT DO NOTHING", &[&h.symbol, &dates, &closes, &volumes]));
        if let Err(e) = r { eprintln!("{}: {}", h.symbol, e); return }
        symbols += 1;
        months += ends.len();
    })?;
    tx.commit()?;
    println!("{} symbols ({} matched to EDGAR filers), {} month-ends", symbols, matched, months);
    Ok(())
}
