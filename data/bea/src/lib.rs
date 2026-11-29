//! The Bureau of Economic Analysis's regional price parities (RPPs) and
//! real personal income (apps.bea.gov/regional/downloads), annual since
//! 2008, kept under cache/ as BEA publishes them:
//!
//! ```text
//! cache/SARPP.csv   price parities by state (US = 100)
//! cache/SARPI.csv   real personal income by state, in constant dollars
//! cache/MARPP.csv   price parities by metro (MSA), and the US's
//!                   nonmetropolitan portion
//! cache/PARPP.csv   price parities of each state's metropolitan and
//!                   nonmetropolitan portions
//! ```
//!
//! The price parities' lines: 1 all items, 2 goods, 3 housing (rents),
//! 4 utilities, 5 other services. SARPI's: 1 real personal income, 2 real
//! per capita personal income, 3 real PCE, 4 real per capita PCE.
//!
//! `read` reads one; bea-fetch (the `fetch` feature) downloads them.

use std::error::Error;
use std::path::PathBuf;

/// The tables: (name, the ZIP BEA publishes it in, the CSV's name prefix
/// inside it).
pub const TABLES: [(&str, &str, &str); 4] = [
    ("SARPP", "SARPP.zip", "SARPP_STATE_"),
    ("SARPI", "SARPP.zip", "SARPI_STATE_"),
    ("MARPP", "MARPP.zip", "MARPP_MSA_"),
    ("PARPP", "PARPP.zip", "PARPP_PORT_"),
];

pub const BASE_URL: &str = "https://apps.bea.gov/regional/zip/";

/// The cache: cache/ next to this crate's manifest.
pub fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache")
}

/// One line of a table for one area.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// FIPS code: "00000" the US, "42000" Pennsylvania, "38300" Pittsburgh
    /// (a metro's CBSA code), "42999" Pennsylvania's nonmetropolitan
    /// portion.
    pub fips: String,
    /// "Pittsburgh, PA (Metropolitan Statistical Area)".
    pub name: String,
    pub line: u32,
    /// "RPPs: All items".
    pub description: String,
    /// Each year with a value.
    pub values: Vec<(i32, f64)>,
}

/// A CSV line's fields, double-quoted ones whole, trimmed.
fn fields(line: &str) -> Vec<String> {
    let (mut out, mut field, mut quoted) = (Vec::new(), String::new(), false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field).trim().to_string()),
            c => field.push(c),
        }
    }
    out.push(field.trim().to_string());
    out
}

/// A table's rows. Its notes at the end, and rows without a line number,
/// are left out.
pub fn parse(csv: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let mut lines = csv.lines();
    let header = fields(lines.next().ok_or("empty file")?);
    let col = |name: &str| header.iter().position(|h| h == name).ok_or_else(|| format!("no {} column", name));
    let (fips, name, line, desc) = (col("GeoFIPS")?, col("GeoName")?, col("LineCode")?, col("Description")?);
    let years: Vec<(usize, i32)> = header.iter().enumerate().filter_map(|(i, h)| Some((i, h.parse().ok()?))).collect();
    let mut rows = Vec::new();
    for l in lines {
        let f = fields(l);
        let Some(Ok(code)) = f.get(line).map(|s| s.parse::<u32>()) else { continue };
        rows.push(Row {
            fips: f[fips].clone(),
            name: f[name].clone(),
            line: code,
            description: f[desc].clone(),
            values: years.iter().filter_map(|&(i, y)| Some((y, f.get(i)?.parse().ok()?))).collect(),
        });
    }
    Ok(rows)
}

/// A cached table's rows, by its name in `TABLES` ("MARPP").
pub fn read(table: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let path = cache_dir().join(format!("{}.csv", table));
    let csv = std::fs::read_to_string(&path).map_err(|e| format!("{}: {} (run bea-fetch)", path.display(), e))?;
    parse(&csv)
}

/// A metro's name as "City, ST", its first principal city and first state:
/// "New York-Newark-Jersey City, NY-NJ-PA (Metropolitan Statistical Area)"
/// is "New York, NY", as Zillow names it.
pub fn short_metro_name(name: &str) -> String {
    let name = name.split(" (").next().unwrap_or(name);
    let (cities, states) = name.rsplit_once(", ").unwrap_or((name, ""));
    let city = cities.split(['-', '/']).next().unwrap_or(cities);
    let state = states.split('-').next().unwrap_or(states);
    format!("{}, {}", city, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rows_and_years() {
        let csv = "GeoFIPS,GeoName,Region,TableName,LineCode,IndustryClassification,Description,Unit,2023,2024\n \
                   \"00000\",\"United States\", ,MARPP,1,\"...\",\"RPPs: All items \",\"Index\",100.000,100.000\n \
                   \"38300\",\"Pittsburgh, PA (Metropolitan Statistical Area)\", ,MARPP,3,\"...\",\" RPPs: Services: Housing \",\"Index\",71.5,(NA)\n\
                   \"Note: See the included footnote file.\"\n";
        let rows = parse(csv).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].fips, "38300");
        assert_eq!(rows[1].line, 3);
        assert_eq!(rows[1].description, "RPPs: Services: Housing");
        assert_eq!(rows[1].values, vec![(2023, 71.5)]);
    }

    #[test]
    fn metro_names_as_zillow_writes_them() {
        assert_eq!(short_metro_name("New York-Newark-Jersey City, NY-NJ-PA (Metropolitan Statistical Area)"), "New York, NY");
        assert_eq!(short_metro_name("Pittsburgh, PA (Metropolitan Statistical Area)"), "Pittsburgh, PA");
        assert_eq!(short_metro_name("Louisville/Jefferson County, KY-IN (Metropolitan Statistical Area)"), "Louisville, KY");
    }
}
