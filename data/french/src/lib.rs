//! Kenneth French's data library (mba.tuck.dartmouth.edu/pages/faculty/
//! ken.french/data_library.html) as a source: the Fama-French factors'
//! monthly returns since 1963, built by French from CRSP (every NYSE, AMEX
//! and NASDAQ stock, delisted ones included), kept under cache/ as he
//! publishes them:
//!
//! ```text
//! cache/F-F_Research_Data_5_Factors_2x3.csv   Mkt-RF SMB HML RMW CMA RF
//! cache/F-F_Momentum_Factor.csv               Mom
//! ```
//!
//! `factors` reads them; french-fetch (the `fetch` feature) downloads them.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;

use chrono::NaiveDate;

/// The files, each (name in the cache, the ZIP French publishes it in).
pub const FILES: [(&str, &str); 2] = [
    ("F-F_Research_Data_5_Factors_2x3", "F-F_Research_Data_5_Factors_2x3_CSV.zip"),
    ("F-F_Momentum_Factor", "F-F_Momentum_Factor_CSV.zip"),
];

/// Where French publishes them.
pub const BASE_URL: &str = "https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/ftp/";

/// The cache: cache/ next to this crate's manifest.
pub fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache")
}

/// One month's factor returns, as fractions (French publishes percent).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Factors {
    /// The market over the risk-free rate.
    pub mkt_rf: f64,
    /// Small minus big.
    pub smb: f64,
    /// High minus low book-to-market: value.
    pub hml: f64,
    /// Robust minus weak operating profitability.
    pub rmw: f64,
    /// Conservative minus aggressive investment.
    pub cma: f64,
    /// The one-month Treasury bill.
    pub rf: f64,
    /// Winners minus losers over the year before (skipping the last month).
    pub mom: f64,
}

/// A file's first table, the monthly one: its column names, and each month
/// (YYYYMM, the first of the month) with its values over 100. The annual
/// table below it, and the notes above, are left out.
pub fn monthly(csv: &str) -> (Vec<String>, Vec<(NaiveDate, Vec<f64>)>) {
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for line in csv.lines() {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let first = fields.first().copied().unwrap_or("");
        if first.is_empty() && fields.len() > 1 && columns.is_empty() {
            columns = fields[1..].iter().map(|s| s.to_string()).collect();
            continue;
        }
        if columns.is_empty() { continue }
        if first.len() != 6 || !first.chars().all(|c| c.is_ascii_digit()) {
            if !rows.is_empty() { break }
            continue;
        }
        let (y, m) = (first[..4].parse().unwrap_or(0), first[4..].parse().unwrap_or(0));
        let Some(month) = NaiveDate::from_ymd_opt(y, m, 1) else { continue };
        let values: Vec<f64> = fields[1..].iter().filter_map(|s| s.parse::<f64>().ok()).map(|v| v / 100.0).collect();
        if values.len() == columns.len() { rows.push((month, values)) }
    }
    (columns, rows)
}

/// The months both files have, by the month's first day.
pub fn factors() -> Result<BTreeMap<NaiveDate, Factors>, Box<dyn Error>> {
    let read = |name: &str| -> Result<String, Box<dyn Error>> {
        let path = cache_dir().join(format!("{}.csv", name));
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {} (run french-fetch)", path.display(), e).into())
    };
    let (cols, five) = monthly(&read(FILES[0].0)?);
    let at = |name: &str| cols.iter().position(|c| c == name).ok_or_else(|| format!("no {} column", name));
    let (m, s, h, r, c, f) = (at("Mkt-RF")?, at("SMB")?, at("HML")?, at("RMW")?, at("CMA")?, at("RF")?);
    let (_, mom) = monthly(&read(FILES[1].0)?);
    let mom: BTreeMap<NaiveDate, f64> = mom.into_iter().filter_map(|(d, v)| Some((d, *v.first()?))).collect();
    Ok(five.into_iter().filter_map(|(d, v)| Some((d, Factors {
        mkt_rf: v[m], smb: v[s], hml: v[h], rmw: v[r], cma: v[c], rf: v[f], mom: *mom.get(&d)?,
    }))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_monthly_table_only() {
        let csv = "This file was created by CMPT_ME_BEME_OP_INV_RETS using the 202509 CRSP database.\n\
                   The 1-month TBill rate data until 202405 are from Ibbotson Associates.\n\n\
                   ,Mkt-RF,SMB,HML,RMW,CMA,RF\n\
                   196307,   -0.39,   -0.48,   -0.81,    0.64,   -1.15,    0.27\n\
                   196308,    5.07,   -0.80,    1.70,    0.40,   -0.38,    0.25\n\n\
                   \x20Annual Factors: January-December \n\
                   ,Mkt-RF,SMB,HML,RMW,CMA,RF\n\
                   1964,   12.51,    0.45,   10.66,    1.10,    6.49,    3.54\n";
        let (cols, rows) = monthly(csv);
        assert_eq!(cols, ["Mkt-RF", "SMB", "HML", "RMW", "CMA", "RF"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].0, NaiveDate::from_ymd_opt(1963, 8, 1).unwrap());
        assert!((rows[1].1[0] - 0.0507).abs() < 1e-12);
    }
}
