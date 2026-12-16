//! Operating metrics the companies report in prose, into Postgres
//! (company_metric): read by lib's equities::metrics from their 8-Ks'
//! press releases and shareholder letters in the EDGAR cache
//! (edgar-documents --exhibits fetches them). With --filings, from their
//! 10-Qs' and 10-Ks' own text instead (edgar-documents --quarterly): the
//! automakers' vehicles (lib's metrics::read_filing), each total as
//! written and the quarters it implies.
//!
//!     edgar-documents --exhibits ABNB
//!     load-metrics [--list FILE ...] [TICKER ...] [TICKER=CIK ...]
//!     edgar-documents --quarterly TSLA GM F RIVN LCID
//!     load-metrics --filings TSLA GM F RIVN LCID

use std::error::Error;

use std::collections::BTreeMap;

use chrono::Datelike;
use edgar::Cache;
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut tickers: Vec<String> = Vec::new();
    let mut filings_mode = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--filings" {
            filings_mode = true;
        } else if a == "--list" {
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
    for arg in &tickers {
        // TICKER=CIK for a company the ticker map lacks (EQR=906107).
        let (ticker, given) = match arg.split_once('=') {
            Some((t, c)) => (t.to_string(), c.parse::<u64>().ok()),
            None => (arg.clone(), None),
        };
        let ticker = &ticker;
        if filings_mode {
            match from_filings(&mut db, &cache, ticker, given) {
                Ok(n) => eprintln!("{}: {} metrics from its 10-Qs and 10-Ks", ticker, n),
                Err(e) => eprintln!("{}: {}", ticker, e),
            }
            continue;
        }
        let result = given.map(Ok).unwrap_or_else(|| cache.cik(ticker)).and_then(|cik| Ok((cik, cache.filings(cik, &["8-K"])?)));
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
                // The exhibits: every HTML document but the 8-K's cover
                // and the statement pages.
                let statement = name.starts_with('r') && name[1..].trim_end_matches(".htm").parse::<u32>().is_ok();
                if !(name.ends_with(".htm") || name.ends_with(".html")) || statement || name == f.primary_document.to_lowercase() { continue }
                let Ok(html) = std::fs::read_to_string(e.path()) else { continue };
                let text = equities::html::text(&html);
                // Tables by market: the release's own quarter.
                if let Some(period) = equities::metrics::release_period(&text) {
                    for m in equities::rent::read(&text) {
                        found += db.execute("INSERT INTO market_metric (accession, cik, ticker, filed, period, market, metric, value)
                                             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                            &[&f.accession, &(cik as i64), ticker, &f.filing_date, &period, &m.market, &m.name, &m.value])?;
                    }
                }
                for mut m in equities::metrics::read(&text) {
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

/// The metrics in a company's 10-Qs and 10-Ks (their primary documents in
/// the cache), each as written; then, for each metric, the quarters its
/// totals imply, each under the filing of the total it came from.
fn from_filings(db: &mut Client, cache: &Cache, ticker: &str, given: Option<u64>) -> Result<u64, Box<dyn Error>> {
    let cik = match given { Some(c) => c, None => cache.cik(ticker)? };
    let mut found = 0;
    // metric → period → (value, accession, filed)
    let mut written: BTreeMap<&'static str, BTreeMap<String, (f64, String, chrono::NaiveDate)>> = BTreeMap::new();
    let mut filings = cache.filings(cik, &["10-K", "10-Q"])?;
    filings.sort_by_key(|f| f.filing_date);
    // Product lines' revenue and cost (the inline XBRL's product axis), the
    // latest filing's figure for each period, and the filing that gave it.
    let mut lines: BTreeMap<(String, equities::ixbrl::Measure, chrono::NaiveDate, chrono::NaiveDate), (f64, String, chrono::NaiveDate)> = BTreeMap::new();
    for f in &filings {
        let path = cache.filing_path(f).join(&f.primary_document);
        let Ok(html) = std::fs::read_to_string(&path) else { continue };
        // Product lines by name ("IPhone"); every other tagged line by its
        // axes and members ("geography=US").
        for p in equities::ixbrl::product_lines(&html).into_iter().chain(equities::ixbrl::dimensional(&html)) {
            lines.insert((p.member, p.measure, p.start, p.end), (p.value, f.accession.clone(), f.filing_date));
        }
        let text = equities::html::text(&html);
        for m in equities::metrics::read_filing(&text) {
            let sentence: String = m.sentence.chars().take(600).collect();
            found += db.execute("INSERT INTO company_metric (accession, cik, ticker, filed, metric, period, value, sentence)
                                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                &[&f.accession, &(cik as i64), &ticker, &f.filing_date, &m.name, &m.period, &m.value, &sentence])?;
            // A later filing's figure for the same period replaces an earlier one.
            written.entry(m.name).or_default().insert(m.period, (m.value, f.accession.clone(), f.filing_date));
        }
    }
    // Each line's quarters, as filed or as the year-to-date totals imply,
    // under the filing of the period's latest figure: "revenue:IPhone",
    // "cost:AutomotiveSales", by the calendar quarter the period ends in.
    let facts: Vec<equities::ixbrl::ProductFact> = lines.iter().map(|((member, measure, start, end), (value, _, _))|
        equities::ixbrl::ProductFact { member: member.clone(), measure: *measure, start: *start, end: *end, value: *value }).collect();
    for (member, measure, end, value, derived) in equities::ixbrl::quarters(&facts) {
        let Some((_, accession, filed)) = lines.iter().filter(|(k, _)| k.0 == member && k.1 == measure && k.3 == end)
            .map(|(_, v)| v).max_by_key(|v| v.2) else { continue };
        let name = format!("{}:{}", measure.name(), member);
        let period = format!("Q{} {}", (end.month() - 1) / 3 + 1, end.year());
        let sentence = if derived { format!("Derived: the year to date less the quarters before it, ending {}.", end) }
            else { format!("The quarter ending {}, as filed (inline XBRL, the product axis).", end) };
        found += db.execute("INSERT INTO company_metric (accession, cik, ticker, filed, metric, period, value, sentence)
                             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
            &[accession, &(cik as i64), &ticker, filed, &name, &period, &value, &sentence])?;
    }
    for (name, by_period) in &written {
        let values: Vec<(String, f64)> = by_period.iter().map(|(p, (v, _, _))| (p.clone(), *v)).collect();
        for (period, value, source) in equities::metrics::quarters(&values) {
            // Under the filing of the total it came from: the latest-dated of them.
            let total = source.split(" less ").next().unwrap_or(&source);
            let Some((_, accession, filed)) = by_period.get(total) else { continue };
            let sentence = format!("Derived: {} (the quarters the totals imply).", source);
            found += db.execute("INSERT INTO company_metric (accession, cik, ticker, filed, metric, period, value, sentence)
                                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                &[accession, &(cik as i64), &ticker, filed, name, &period, &value, &sentence])?;
        }
    }
    Ok(found)
}
