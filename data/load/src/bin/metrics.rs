//! Operating metrics the companies report in prose, into Postgres
//! (company_metric): read by lib's equities::metrics from their 8-Ks'
//! press releases and shareholder letters in the EDGAR cache
//! (edgar-documents --exhibits fetches them).
//!
//!     edgar-documents --exhibits ABNB
//!     load-metrics [--list FILE ...] [TICKER ...]

use std::error::Error;

use chrono::Datelike;
use edgar::Cache;
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut tickers: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--list" {
            tickers.extend(edgar::read_list(args.next().ok_or("--list needs a file")?)?);
        } else {
            tickers.push(a.to_uppercase());
        }
    }
    if tickers.is_empty() {
        return Err("usage: load-metrics [--list FILE ...] [TICKER ...]".into());
    }
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let cache = Cache::new(Cache::default_dir());
    for ticker in &tickers {
        let result = cache.cik(ticker).and_then(|cik| Ok((cik, cache.filings(cik, &["8-K"])?)));
        let (cik, filings) = match result {
            Ok(x) => x,
            Err(e) => { eprintln!("{}: {}", ticker, e); continue }
        };
        let mut found = 0;
        for f in &filings {
            let dir = cache.filing_path(f);
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if !(name.contains("ex99") || name.contains("ex-99") || name.contains("exhibit99")) { continue }
                let Ok(html) = std::fs::read_to_string(e.path()) else { continue };
                for mut m in equities::metrics::read(&equities::labor::text_of_html(&html)) {
                    // A bare quarter ("Q4") is the last one by that name
                    // before the filing: Q4 in a February letter is last year's.
                    if let Some(q) = m.period.strip_prefix('Q').and_then(|q| q.parse::<u32>().ok()).filter(|_| m.period.len() == 2) {
                        let filed_q = (f.filing_date.month() - 1) / 3 + 1;
                        let year = if q < filed_q { f.filing_date.year() } else { f.filing_date.year() - 1 };
                        m.period = format!("Q{} {}", q, year);
                    }
                    let sentence: String = m.sentence.chars().take(600).collect();
                    found += db.execute("INSERT INTO company_metric (accession, cik, ticker, filed, metric, period, value, sentence)
                                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                        &[&f.accession, &(cik as i64), ticker, &f.filing_date, &m.name, &m.period, &m.value, &sentence])?;
                }
            }
        }
        eprintln!("{}: {} metrics", ticker, found);
    }
    Ok(())
}
