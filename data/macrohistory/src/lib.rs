//! The Jordà-Schularick-Taylor Macrohistory Database (macrohistory.net),
//! release 6: a row per country and year since 1870, with the total
//! returns of the "Rate of Return on Everything" (Jordà, Knoll, Kuvshinov,
//! Schularick and Taylor, QJE 2019) among its columns:
//!
//! ```text
//! eq_tr          equities' total return, nominal
//! housing_tr     housing's total return (price change plus net rent)
//! housing_rent_rtn   housing's net rent over its price
//! bond_tr        government bonds' total return
//! bill_rate      the bill rate
//! ltrate         the long-term government bond's yield, percent
//! cpi            consumer prices, an index
//! ```
//!
//! Kept under cache/ as published (JSTdatasetR6.xlsx); `read` reads it,
//! macrohistory-fetch (the `fetch` feature) downloads it.

use std::collections::HashMap;
use std::error::Error;
use std::path::PathBuf;

use calamine::{Data, Reader, Xlsx};

/// Where the release's spreadsheet is published (the link the database's
/// page gives; a new release has a new one).
pub const URL: &str = "https://www.macrohistory.net/app/download/9834512569/JSTdatasetR6.xlsx";
pub const FILE: &str = "JSTdatasetR6.xlsx";

/// The cache: cache/ next to this crate's manifest.
pub fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache")
}

/// One country's year.
#[derive(Clone, Debug, PartialEq)]
pub struct Year {
    /// "USA", "GBR".
    pub iso: String,
    pub country: String,
    pub year: i32,
    /// Its numeric columns, by name; a blank cell is absent.
    pub values: HashMap<String, f64>,
}

impl Year {
    pub fn get(&self, column: &str) -> Option<f64> {
        self.values.get(column).copied()
    }
}

/// The dataset's rows: the first sheet, its first row the column names.
pub fn parse(bytes: Vec<u8>) -> Result<Vec<Year>, Box<dyn Error>> {
    let mut book: Xlsx<_> = Xlsx::new(std::io::Cursor::new(bytes))?;
    let sheet = book.sheet_names().first().cloned().ok_or("no sheets")?;
    let range = book.worksheet_range(&sheet)?;
    let mut rows = range.rows();
    let header: Vec<String> = rows.next().ok_or("empty sheet")?.iter().map(|c| c.to_string()).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or_else(|| format!("no {} column", name));
    let (iso, country, year) = (col("iso")?, col("country")?, col("year")?);
    let number = |c: &Data| match c {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        _ => None,
    };
    let mut out = Vec::new();
    for row in rows {
        let Some(y) = row.get(year).and_then(number) else { continue };
        out.push(Year {
            iso: row.get(iso).map(|c| c.to_string()).unwrap_or_default(),
            country: row.get(country).map(|c| c.to_string()).unwrap_or_default(),
            year: y as i32,
            values: header.iter().enumerate()
                .filter(|(i, _)| ![iso, country, year].contains(i))
                .filter_map(|(i, h)| Some((h.clone(), number(row.get(i)?)?)))
                .collect(),
        });
    }
    Ok(out)
}

/// The cached dataset.
pub fn read() -> Result<Vec<Year>, Box<dyn Error>> {
    let path = cache_dir().join(FILE);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {} (run macrohistory-fetch)", path.display(), e))?;
    parse(bytes)
}
