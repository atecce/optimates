//! SEC EDGAR as a source, the way `gutenberg` is one for books: companies'
//! filing lists and the statement pages of their 10-Q, 10-K and 20-F filings,
//! kept on disk under `cache/`:
//!
//! ```text
//! cache/company_tickers.json           ticker -> CIK
//! cache/<cik>/submissions.json         the company's filings
//! cache/<cik>/CIK…-submissions-001.json   older filings, paged out
//! cache/<cik>/<accession>/FilingSummary.xml
//! cache/<cik>/<accession>/R2.htm …     the statement pages
//! ```
//!
//! `Cache` reads this and never touches the network. With the `fetch`
//! feature, `Client` downloads into it, and the `fetch` executable runs the
//! client over a list of tickers. Reading what's fetched is atecce/lib's
//! `equities::sources::edgar` (the filing list, `FilingSummary.xml`, the
//! statement pages: `filing::EdgarFiling` implements equities'
//! `Statements`), re-exported here, the same code the apps read EDGAR with.
//! README.md explains the statement pages (R2.htm …) and what is in git.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub mod funds;
pub use equities::sources::edgar::{
    calamine, filing, filings_of, find_cik, parse_cik, parse_filing_summary, sheet_info, statement_pages, xlsx,
    Company, EdgarError, Filing, FilingColumns, Report, Submissions, TickerMap, FORMS,
};
pub use funds::{Census, DataSet, Flow, FundClass, Holding, MonthlyReturn, Portfolio};

#[cfg(feature = "fetch")]
mod client;
#[cfg(feature = "fetch")]
pub use client::{Client, USER_AGENT};

/// Written in a filing's directory when EDGAR has no rendered statements for
/// it (filings before XBRL), so it is not requested again.
const NO_SUMMARY: &str = "FilingSummary.missing";

/// The cache, read only.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Cache {
        Cache { dir: dir.into() }
    }

    /// `cache/` next to this crate's manifest, the one cache whatever
    /// directory a program runs in; `EDGAR_CACHE` names another (a worktree
    /// sharing the main checkout's).
    pub fn default_dir() -> PathBuf {
        std::env::var_os("EDGAR_CACHE").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("cache"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn tickers_path(&self) -> PathBuf {
        self.dir.join("company_tickers.json")
    }

    fn company_dir(&self, cik: u64) -> PathBuf {
        self.dir.join(cik.to_string())
    }

    pub fn filing_path(&self, f: &Filing) -> PathBuf {
        self.company_dir(f.cik).join(f.accession_dir())
    }

    /// Whether any of the company's filings got pages after `since`: a
    /// filing's directory changes when a page is written into it. (The
    /// filing lists, rewritten every night, are not counted.)
    pub fn changed_since(&self, cik: u64, since: std::time::SystemTime) -> bool {
        let Ok(entries) = fs::read_dir(self.company_dir(cik)) else { return false };
        entries.flatten().any(|e| e.metadata().is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t > since)))
    }

    /// The company's name and where its shares trade, from its filing list.
    pub fn company(&self, cik: u64) -> Result<Company, Box<dyn Error>> {
        read_json(&self.company_dir(cik).join("submissions.json"))
    }

    /// The company's Central Index Key, from the SEC's ticker map.
    /// `ticker` can also be a CIK, written `CIK1018724`: a company without a
    /// ticker (acquired, bankrupt, delisted, or never listed), which the
    /// ticker map doesn't have.
    pub fn cik(&self, ticker: &str) -> Result<u64, Box<dyn Error>> {
        if let Some(cik) = parse_cik(ticker) {
            return Ok(cik);
        }
        let path = self.tickers_path();
        let map: TickerMap = read_json(&path)?;
        find_cik(&map, ticker).ok_or_else(|| EdgarError::TickerNotFound(ticker.to_string()).into())
    }

    /// The company's filings of the given forms, oldest first.
    pub fn filings(&self, cik: u64, forms: &[&str]) -> Result<Vec<Filing>, Box<dyn Error>> {
        let dir = self.company_dir(cik);
        let subs: Submissions = read_json(&dir.join("submissions.json"))?;
        let mut pages = vec![subs.filings.recent];
        for file in &subs.filings.files {
            pages.push(read_json(&dir.join(&file.name))?);
        }
        Ok(filings_of(cik, pages, forms))
    }

    /// The directory holding the filing's `FilingSummary.xml` and pages.
    pub fn filing(&self, f: &Filing) -> Result<PathBuf, Box<dyn Error>> {
        let dir = self.filing_path(f);
        if dir.join(NO_SUMMARY).exists() {
            return Err(EdgarError::NoFilingSummary.into());
        }
        if !dir.join("FilingSummary.xml").exists() {
            return Err(EdgarError::NotFetched(dir).into());
        }
        Ok(dir)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Box<dyn Error>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(EdgarError::NotFetched(path.to_path_buf()).into()),
        Err(e) => Err(e.into()),
    }
}

/// Tickers from a list file: separated by spaces, commas or newlines, with
/// `#` starting a comment.
pub fn read_list(path: impl AsRef<Path>) -> std::io::Result<Vec<String>> {
    Ok(fs::read_to_string(path)?.lines()
        .flat_map(|line| line.split('#').next().unwrap_or("").split([' ', '\t', ','])
            .filter(|t| !t.is_empty()).map(str::to_string).collect::<Vec<_>>())
        .collect())
}
