//! Stooq's bulk file of US daily prices: one text file per symbol inside
//! the zip (`data/daily/us/nasdaq stocks/1/aapl.us.txt`), each line
//!
//! ```text
//! <TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,<HIGH>,<LOW>,<CLOSE>,<VOL>,<OPENINT>
//! AAPL.US,D,20200828,000000,122.029,122.448,120.639,120.863,193752082.4,0
//! ```
//!
//! Prices are adjusted for splits and dividends (AAPL's close the day
//! before its 4-for-1 split reads 120.86, not the 499.23 traded): total
//! returns. Volumes are adjusted too, so fractional.

use std::error::Error;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

/// The cache: cache/ next to this crate's manifest, holding the file as
/// downloaded, unzipped (`data/daily/us/...`, as a browser may unzip it) or
/// not (`d_us_txt.zip`).
pub fn cache_path() -> PathBuf {
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache");
    let dir = cache.join("data");
    if dir.is_dir() { dir } else { cache.join("d_us_txt.zip") }
}

/// One day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub date: NaiveDate,
    /// Adjusted for splits and dividends.
    pub close: f64,
    pub volume: f64,
}

/// A symbol's history.
#[derive(Debug)]
pub struct History {
    /// As the market writes it: "AAPL", "BRK-B" (Stooq's "BRK-B.US", its
    /// suffix dropped and upper-cased).
    pub symbol: String,
    /// Where in the zip: "nasdaq stocks", "nyse etfs", ...
    pub group: String,
    pub bars: Vec<Bar>,
}

/// Every symbol in the zip, or in the directory it unzips to, each passed
/// to `f` as it is read (the file is large; nothing is kept).
pub fn each(path: &Path, mut f: impl FnMut(History)) -> Result<usize, Box<dyn Error>> {
    if path.is_dir() {
        let mut n = 0;
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)? {
                let p = entry?.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|e| e == "txt") {
                    // The group is the folder under daily/us: "nasdaq stocks".
                    let parts: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                    let group = parts.iter().position(|c| c == "us").and_then(|i| parts.get(i + 1)).cloned().unwrap_or_default();
                    if let Some(h) = parse(std::fs::File::open(&p)?, group)? {
                        f(h);
                        n += 1;
                    }
                }
            }
        }
        return Ok(n);
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut n = 0;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let name = file.name().to_string();
        if !name.ends_with(".txt") {
            continue;
        }
        let group = name.split('/').nth(3).unwrap_or("").to_string();
        if let Some(h) = parse(file, group)? {
            f(h);
            n += 1;
        }
    }
    Ok(n)
}

/// One symbol's file; None if it has no rows.
pub fn parse(reader: impl Read, group: String) -> Result<Option<History>, Box<dyn Error>> {
    let mut symbol = None;
    let mut bars = Vec::new();
    for line in BufReader::new(reader).lines() {
        let line = line?;
        if line.starts_with('<') || line.trim().is_empty() {
            continue;
        }
        let c: Vec<&str> = line.split(',').collect();
        if c.len() < 9 {
            continue;
        }
        if symbol.is_none() {
            symbol = Some(c[0].trim_end_matches(".US").to_uppercase());
        }
        let (Ok(date), Ok(close), Ok(volume)) = (NaiveDate::parse_from_str(c[2], "%Y%m%d"), c[7].parse::<f64>(), c[8].parse::<f64>()) else {
            continue;
        };
        bars.push(Bar { date, close, volume });
    }
    Ok(symbol.map(|symbol| History { symbol, group, bars }))
}

impl History {
    /// The last bar of each month.
    pub fn month_ends(&self) -> Vec<Bar> {
        let mut out: Vec<Bar> = Vec::new();
        for b in &self.bars {
            match out.last_mut() {
                Some(last) if (last.date.year_ce(), last.date.month0()) == (b.date.year_ce(), b.date.month0()) => *last = *b,
                _ => out.push(*b),
            }
        }
        out
    }
}

use chrono::Datelike;

#[cfg(test)]
mod tests {
    use super::*;

    const AAPL: &str = "<TICKER>,<PER>,<DATE>,<TIME>,<OPEN>,<HIGH>,<LOW>,<CLOSE>,<VOL>,<OPENINT>\n\
        AAPL.US,D,20200827,000000,123.133,123.446,119.923,121.048,160627894.89,0\n\
        AAPL.US,D,20200828,000000,122.029,122.448,120.639,120.863,193752082.41,0\n\
        AAPL.US,D,20200831,000000,123.545,126.845,122.019,124.965,233067132.26,0\n\
        AAPL.US,D,20200901,000000,128.564,130.533,126.422,129.936,157445081.84,0\n";

    #[test]
    fn reads_a_symbol_and_its_month_ends() {
        let h = parse(AAPL.as_bytes(), "nasdaq stocks".into()).unwrap().unwrap();
        assert_eq!((h.symbol.as_str(), h.bars.len()), ("AAPL", 4));
        let m = h.month_ends();
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].date, m[0].close), (NaiveDate::from_ymd_opt(2020, 8, 31).unwrap(), 124.965));
        assert_eq!(m[1].date, NaiveDate::from_ymd_opt(2020, 9, 1).unwrap());
    }
}
