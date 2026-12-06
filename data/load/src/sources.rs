//! The source caches on disk, as `equities::statements`: each filing a
//! `Box<dyn Statements>` with its contents and what it is (`Filed`), made
//! here, at the edge, from each source's own description of it. `equities`
//! reads them and opens no file.

use std::error::Error;

use equities::item::{Filed, Source};
use edgar::filing::EdgarFiling;
use equities::sources::edinet::report::EdinetReport;
use equities::sources::mops::report::MopsReport;
use equities::statements::Statements;
use equities::Ticker;

/// A company's filings in a source's cache, ready to read, and what isn't.
#[derive(Default)]
pub struct Company {
    pub filings: Vec<Box<dyn Statements>>,
    /// Listed by the source but not in the cache yet.
    pub not_fetched: usize,
    /// Filed before the source rendered statements (EDGAR before 2009), or
    /// not a report the readers read.
    pub without_statements: usize,
    /// What failed, as messages for the caller to report.
    pub failures: Vec<String>,
}

/// A company's 10-Ks, 10-Qs and 20-Fs in the EDGAR cache.
pub fn edgar(cache: &edgar::Cache, ticker: Ticker) -> Result<Company, Box<dyn Error>> {
    edgar_cik(cache, cache.cik(ticker.as_str())?, ticker)
}

/// A filer's filings by its CIK, for one with no ticker (a captive
/// lender); `ticker` only labels its values in memory ("CIK38009").
pub fn edgar_cik(cache: &edgar::Cache, cik: u64, ticker: Ticker) -> Result<Company, Box<dyn Error>> {
    let mut company = Company::default();
    for f in cache.filings(cik, &edgar::FORMS)? {
        let filed = Filed {
            accession: f.accession.clone(),
            filed: f.filing_date,
            source: Source::Edgar,
            form: f.form.clone(),
            period_end: Some(f.report_date),
        };
        match cache.filing(&f).and_then(|dir| edgar_statements(&dir, filed, ticker, equities::Issuer::Sec(cik))) {
            Ok(s) => company.filings.push(Box::new(s)),
            Err(e) => match e.downcast_ref::<edgar::EdgarError>() {
                Some(edgar::EdgarError::NoFilingSummary) => company.without_statements += 1,
                Some(edgar::EdgarError::NotFetched(_)) => company.not_fetched += 1,
                _ => company.failures.push(format!("{} {} {}: {}", ticker, f.form, f.accession, e)),
            },
        }
    }
    Ok(company)
}

/// One EDGAR filing from its folder: the index now, the pages as read.
fn edgar_statements(dir: &std::path::Path, filed: Filed, ticker: Ticker, issuer: equities::Issuer) -> Result<EdgarFiling, Box<dyn Error>> {
    let summary = std::fs::read_to_string(dir.join("FilingSummary.xml"))?;
    let folder = dir.to_path_buf();
    let pages: edgar::filing::Pages = Box::new(move |file| Ok(std::fs::read_to_string(folder.join(file))?));
    Ok(EdgarFiling::new(filed, ticker, issuer, &summary, pages))
}

/// A company's annual, semiannual and quarterly reports in the EDINET cache.
pub fn edinet(cache: &edinet::Cache, ticker: Ticker) -> Result<Company, Box<dyn Error>> {
    let mut company = Company::default();
    for d in &cache.reports(ticker.as_str())? {
        let Some(kind) = d.doc_type.as_deref().and_then(|t| equities::sources::edinet::report::kind(t, d.description.as_deref())) else {
            company.without_statements += 1;
            continue;
        };
        // "2025-06-18 09:00", Japan time: the day is when the market learned of it.
        let Some(submitted) = d.submitted.as_deref().and_then(|s| s.get(..10)).and_then(|s| s.parse().ok()) else {
            company.failures.push(format!("{} {}: no submission date", ticker, d.doc_id));
            continue;
        };
        let filed = Filed {
            accession: d.doc_id.clone(),
            filed: submitted,
            source: Source::Edinet,
            form: d.doc_type.clone().unwrap_or_default(),
            period_end: d.period_end,
        };
        match cache.csv_files(d) {
            // Who filed it: the report's own EDINET code. Its files are
            // opened from the cache when the report is read, and streamed.
            Ok(paths) => match d.edinet_code.as_deref().and_then(equities::Issuer::edinet_code) {
                Some(issuer) => company.filings.push(Box::new(EdinetReport::new(filed, ticker, issuer, kind, Box::new(move || {
                    paths.iter().map(|p| {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                        Ok((name, Box::new(std::fs::File::open(p)?) as Box<dyn std::io::Read>))
                    }).collect()
                })))),
                None => company.failures.push(format!("{} {}: no EDINET code", ticker, d.doc_id)),
            },
            Err(e) => match e.downcast_ref::<edinet::EdinetError>() {
                Some(edinet::EdinetError::NotFetched(_)) => company.not_fetched += 1,
                _ => company.failures.push(format!("{} {}: {}", ticker, d.doc_id, e)),
            },
        }
    }
    Ok(company)
}

/// A company's quarterly and annual reports in the MOPS cache.
pub fn mops(cache: &mops::Cache, ticker: Ticker) -> Result<Company, Box<dyn Error>> {
    let mut company = Company::default();
    for report in cache.reports(ticker.as_str())? {
        let filed = Filed {
            accession: report.id(),
            // MOPS gives no filing day: the legal deadline stands in.
            filed: report.due(),
            source: Source::Mops,
            form: if report.quarter == 4 { "annual".into() } else { format!("Q{}", report.quarter) },
            period_end: Some(report.period_end()),
        };
        // The page from the cache, opened when the report is read.
        let path = report.path;
        company.filings.push(Box::new(MopsReport::new(filed, ticker, Box::new(move || {
            Ok(Box::new(std::fs::File::open(&path)?) as Box<dyn std::io::Read>)
        }))));
    }
    Ok(company)
}

/// An EDGAR filing from its folder, as the reader alone, for tools that
/// read one statement at a time (dump_filing, trace).
pub fn edgar_filing(dir: &std::path::Path, ticker: Ticker, issuer: equities::Issuer) -> Result<edgar::filing::Reader, Box<dyn Error>> {
    let summary = std::fs::read_to_string(dir.join("FilingSummary.xml"))?;
    let folder = dir.to_path_buf();
    let pages: edgar::filing::Pages = Box::new(move |file| Ok(std::fs::read_to_string(folder.join(file))?));
    Ok(edgar::filing::reader(dir.display().to_string(), &summary, ticker, issuer, pages))
}

/// An EDGAR Financial_Report.xlsx from disk: `edgar::xlsx::reader`.
pub fn edgar_workbook(path: &std::path::Path, ticker: Ticker, issuer: equities::Issuer) -> Result<edgar::xlsx::Reader, Box<dyn Error>> {
    edgar::xlsx::reader(std::fs::read(path)?, ticker, issuer)
}

/// A FRED series from the fred cache, as equities' Series (its days with a
/// value).
pub fn fred_series(id: &str) -> Result<stats::Series, Box<dyn Error>> {
    let s = fred::Cache::new(fred::Cache::default_dir()).series(id)?;
    Ok(stats::Series::new(s.observations.iter().filter_map(|o| Some((o.date, o.value?)))))
}

/// A ticker's daily closes, and its splits (the days it split, each the new
/// shares per old), from its prices as the tiingo cache has them.
pub fn closes_and_splits(prices: &[tiingo::Price]) -> (stats::Series, stats::Series) {
    let closes = stats::Series::new(prices.iter().filter_map(|p| Some((p.day()?, p.close))));
    let splits = stats::Series::new(prices.iter()
        .filter(|p| p.split_factor > 0.0 && p.split_factor != 1.0)
        .filter_map(|p| Some((p.day()?, p.split_factor))));
    (closes, splits)
}

/// The issuer a listing lists: a Taipei listing (2330.TW) its MOPS company
/// code; a Tokyo listing (7203.T) the EDINET code its reports carry; any
/// other its CIK, from the SEC's ticker map. The company modules are found
/// by it (equities::company).
pub fn issuer(edgar: &edgar::Cache, edinet: &edinet::Cache, ticker: Ticker) -> Result<equities::Issuer, Box<dyn Error>> {
    let t = ticker.as_str();
    if let Some(code) = t.strip_suffix(".TW") {
        return Ok(equities::Issuer::Mops(code.parse()?));
    }
    if t.ends_with(".T") {
        return edinet.reports(t)?.iter().find_map(|d| d.edinet_code.as_deref().and_then(equities::Issuer::edinet_code))
            .ok_or_else(|| format!("{}: no EDINET code in its cached reports", t).into());
    }
    Ok(equities::Issuer::Sec(edgar.cik(t)?))
}
