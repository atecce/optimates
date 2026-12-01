//! MOPS, Taiwan's register of listed companies' filings, on the server:
//! each company's quarterly reports kept as MOPS serves them (Big5-encoded
//! HTML) under `cache/`, read with lib's equities::sources::mops (where the
//! reports are, and how they're read):
//!
//! ```text
//! cache/<code>/<year>Q<quarter>.html    the report: balance sheet, statement
//!                                       of comprehensive income, cash flows
//! cache/<code>/<year>Q<quarter>.none    MOPS has no report for that quarter
//! ```
//!
//! Bulk zips of every company's XBRL per quarter also exist, but are served
//! at about 15 KB/s. `Cache` reads all this and never touches the network.
//! With the `fetch` feature, `Client` downloads into it, and `mops-fetch`
//! runs it.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use equities::sources::mops;

#[cfg(feature = "fetch")]
mod client;
#[cfg(feature = "fetch")]
pub use client::{Client, Fetched};

/// A quarter's report, cached.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Report {
    pub code: String,
    pub year: i32,
    /// 1 to 4; the fourth is the annual report.
    pub quarter: u32,
    pub path: PathBuf,
}

impl Report {
    /// An identifier for the report, standing in for an accession number:
    /// "MOPS-2330-2025Q2".
    pub fn id(&self) -> String {
        mops::id(&self.code, self.year, self.quarter)
    }

    /// The last day of the quarter.
    pub fn period_end(&self) -> chrono::NaiveDate {
        mops::quarter_end(self.year, self.quarter)
    }

    /// When the report was due, standing in for when it was filed.
    pub fn due(&self) -> chrono::NaiveDate {
        mops::due(self.year, self.quarter)
    }
}

/// The cache, read only.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Cache {
        Cache { dir: dir.into() }
    }

    /// `cache/` next to this crate's manifest; `MOPS_CACHE` names another.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("MOPS_CACHE").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("cache"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Where a quarter's report (`ext` "html") or its absence ("none") is kept.
    pub fn path(&self, code: &str, year: i32, quarter: u32, ext: &str) -> PathBuf {
        self.dir.join(code).join(format!("{}Q{}.{}", year, quarter, ext))
    }

    /// The company's cached reports, oldest first.
    pub fn reports(&self, ticker: &str) -> Result<Vec<Report>, Box<dyn Error>> {
        let code = mops::code(ticker);
        let dir = self.dir.join(&code);
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {} (run mops-fetch first)", dir.display(), e))?;
        let mut reports: Vec<Report> = entries.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".html")?;
            let (y, q) = stem.split_once('Q')?;
            Some(Report { code: code.clone(), year: y.parse().ok()?, quarter: q.parse().ok()?, path: e.path() })
        }).collect();
        reports.sort();
        Ok(reports)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        let r = Report { code: "2330".into(), year: 2025, quarter: 4, path: PathBuf::new() };
        assert_eq!(r.id(), "MOPS-2330-2025Q4");
        assert_eq!(r.period_end().to_string(), "2025-12-31");
        assert_eq!(r.due().to_string(), "2026-03-31");
    }
}
