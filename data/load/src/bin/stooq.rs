//! Stooq's bulk file into Postgres: each symbol's month-end prices
//! (adjusted for splits and dividends) and its span, matched to its EDGAR
//! filer by the SEC's ticker map.
//!
//!     load-stooq [PATH]      # default: stooq/cache/data (unzipped), or the zip
//!     load-stooq --days LIST [PATH]
//!
//! The daily prices stay in the zip; the month-ends are what the valuation
//! and return tests use. With --days, only the daily prices of the symbols
//! LIST names (one a line, # comments: data/stooq/interest.txt, the
//! companies of interest) go into stooq_day, replacing theirs there.

use std::collections::{HashMap, HashSet};
use std::error::Error;

use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let days = args.iter().position(|a| a == "--days").map(|i| args.get(i + 1).cloned().ok_or("--days needs a list")).transpose()?;
    let path = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--days"))
        .map(|(_, a)| std::path::PathBuf::from(a)).unwrap_or_else(stooq::cache_path);
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    if let Some(list) = days {
        return load_days(&path, &std::fs::read_to_string(&list).map_err(|e| format!("{}: {}", list, e))?);
    }

    // Ticker to CIK, from the SEC's map ("BRK-B" as Stooq writes it).
    let edgar = edgar::Cache::new(edgar::Cache::default_dir());
    let map: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(edgar.dir().join("company_tickers.json"))?)?;
    let mut ciks: HashMap<String, i64> = HashMap::new();
    for row in map.as_object().into_iter().flat_map(|m| m.values()) {
        if let (Some(cik), Some(t)) = (row["cik_str"].as_i64(), row["ticker"].as_str()) {
            ciks.insert(t.to_uppercase().replace('.', "-"), cik);
        }
    }

    let mut db = Client::connect(&load::default_url(), NoTls)?;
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

/// The daily prices of the symbols `list` names into stooq_day.
fn load_days(path: &std::path::Path, list: &str) -> Result<(), Box<dyn Error>> {
    let wanted: HashSet<String> = list.lines().map(|l| l.split('#').next().unwrap_or("").trim().to_uppercase())
        .filter(|l| !l.is_empty()).collect();
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut tx = db.transaction()?;
    let (mut found, mut rows) = (HashSet::new(), 0);
    stooq::each(path, |h| {
        if !wanted.contains(&h.symbol) || !found.insert(h.symbol.clone()) { return }
        let dates: Vec<chrono::NaiveDate> = h.bars.iter().map(|b| b.date).collect();
        let closes: Vec<f64> = h.bars.iter().map(|b| b.close).collect();
        let volumes: Vec<f64> = h.bars.iter().map(|b| b.volume).collect();
        let r = tx.execute("DELETE FROM stooq_day WHERE symbol = $1", &[&h.symbol])
            .and_then(|_| tx.execute("INSERT INTO stooq_day (symbol, date, close, volume)
                                      SELECT $1, d, c, v FROM unnest($2::date[], $3::float8[], $4::float8[]) AS x(d, c, v)
                                      ON CONFLICT DO NOTHING", &[&h.symbol, &dates, &closes, &volumes]));
        match r {
            Ok(n) => rows += n,
            Err(e) => eprintln!("{}: {}", h.symbol, e),
        }
    })?;
    tx.commit()?;
    let mut missing: Vec<&String> = wanted.iter().filter(|s| !found.contains(*s)).collect();
    missing.sort();
    println!("{} of {} symbols, {} days{}", found.len(), wanted.len(), rows,
        if missing.is_empty() { String::new() } else { format!("; not in the file: {:?}", missing) });
    Ok(())
}
