//! What the companies say about their people, into Postgres (labor): each
//! 10-K's headcount and each proxy statement's median employee pay and CEO
//! pay ratio, read by lib's equities::labor from the filings' own text in
//! the EDGAR cache (edgar-documents fetches them).
//!
//!     edgar-documents --list data/stooq/interest.txt
//!     load-labor [--list FILE ...] [TICKER ...]
//!
//! A filing already read is skipped; one where nothing was found is kept
//! with no figures, so a better reader can be run over them again by
//! deleting those rows.

use std::error::Error;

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
        return Err("usage: load-labor [--list FILE ...] [TICKER ...]".into());
    }
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let cache = Cache::new(Cache::default_dir());
    for ticker in &tickers {
        let result = cache.cik(ticker).and_then(|cik| Ok((cik, cache.filings(cik, &["10-K", "DEF 14A"])?)));
        let (cik, filings) = match result {
            Ok(x) => x,
            Err(e) => { eprintln!("{}: {}", ticker, e); continue }
        };
        let (mut read, mut found) = (0, 0);
        for f in &filings {
            if f.primary_document.is_empty() { continue }
            let path = cache.filing_path(f).join(&f.primary_document);
            let Ok(html) = std::fs::read_to_string(&path) else { continue };
            if db.query_opt("SELECT 1 FROM labor WHERE accession = $1", &[&f.accession])?.is_some() { continue }
            let text = equities::labor::text_of_html(&html);
            let (employees, median_pay, pay_ratio, sentence) = if f.form == "10-K" {
                equities::labor::headcount(&text).map(|h| (Some(h.employees), None, None, h.sentence))
            } else {
                equities::labor::pay_ratio(&text).map(|p| (None, p.median_pay, p.ratio, p.sentence))
            }.unwrap_or((None, None, None, String::new()));
            if !sentence.is_empty() { found += 1 }
            read += 1;
            // The evidence, not the filing.
            let sentence: String = sentence.chars().take(600).collect();
            db.execute("INSERT INTO labor (accession, cik, ticker, form, report_date, filed, employees, median_pay, pay_ratio, sentence)
                        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (accession) DO NOTHING",
                &[&f.accession, &(cik as i64), ticker, &f.form, &f.report_date, &f.filing_date, &employees, &median_pay, &pay_ratio, &sentence])?;
        }
        eprintln!("{}: {} filings read, {} with figures", ticker, read, found);
    }
    Ok(())
}
