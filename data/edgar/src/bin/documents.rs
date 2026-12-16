//! The companies' filings' own text, into the EDGAR cache: each 10-K's and
//! proxy statement's primary document, for what only the prose says (the
//! headcount, the median employee's pay: load-labor reads them).
//!
//!     edgar-documents [--exhibits | --quarterly [--since YEAR]] [--list FILE ...] [TICKER ...]
//!
//! 10-Ks from 2019, when the human capital disclosure began to be asked
//! for (required from November 2020), and proxy statements (DEF 14A) from
//! 2018, the pay ratio's first year. A document already cached is kept.
//! With --quarterly, the 10-Qs from 2019 too, for what the quarters' prose
//! says (the automakers' vehicles produced and delivered: load-metrics).

use std::error::Error;

use chrono::NaiveDate;
use edgar::{Cache, Client, USER_AGENT};

fn main() -> Result<(), Box<dyn Error>> {
    let mut tickers: Vec<String> = Vec::new();
    let mut exhibits = false;
    let mut quarterly = false;
    // --since YEAR: 10-Ks and 10-Qs from that year (2019 otherwise).
    let mut from_year = 2019;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--list" {
            tickers.extend(edgar::read_list(args.next().ok_or("--list needs a file")?)?);
        } else if a == "--exhibits" {
            exhibits = true;
        } else if a == "--quarterly" {
            quarterly = true;
        } else if a == "--since" {
            from_year = args.next().and_then(|y| y.parse().ok()).ok_or("--since needs a year")?;
        } else {
            tickers.push(a.to_uppercase());
        }
    }
    tickers.retain(|t| !t.ends_with(".T"));
    if tickers.is_empty() {
        return Err("usage: edgar-documents [--list FILE ...] [TICKER ...]".into());
    }
    let client = Client::new(USER_AGENT, Cache::new(Cache::default_dir()))?;
    let since = |form: &str| if form == "10-K" || form == "10-Q" { NaiveDate::from_ymd_opt(from_year, 1, 1).unwrap() } else { NaiveDate::from_ymd_opt(2018, 1, 1).unwrap() };
    for ticker in &tickers {
        let before = client.requests();
        // With --exhibits: the 8-Ks' press releases and shareholder letters
        // (EX-99), where companies report the operating metrics no
        // statement carries.
        let forms: &[&str] = if exhibits { &["8-K"] } else if quarterly { &["10-K", "10-Q"] } else { &["10-K", "DEF 14A"] };
        let result = client.cik(ticker).and_then(|cik| client.filings(cik, forms));
        let filings = match result {
            Ok(f) => f,
            Err(e) => { eprintln!("{}: {}", ticker, e); continue }
        };
        let (mut ok, mut failed) = (0, 0);
        for f in filings.iter().filter(|f| f.filing_date >= since(&f.form)) {
            let got = if exhibits { client.fetch_exhibits(f).map(|p| p.len()) } else { client.fetch_document(f).map(|_| 1) };
            match got {
                Ok(n) => ok += n,
                Err(e) => { failed += 1; eprintln!("{} {} {}: {}", ticker, f.form, f.accession, e) }
            }
        }
        eprintln!("{}: {} documents, {} failed, {} requests", ticker, ok, failed, client.requests() - before);
    }
    Ok(())
}
