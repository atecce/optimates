//! Zillow Research's public data (zillow.com/research/data) as a source:
//! by metro area, monthly, kept under cache/ as Zillow publishes it:
//!
//! ```text
//! cache/Metro_zhvi.csv   home values: the typical home (the middle third,
//!                        single-family and condos), smoothed, seasonally
//!                        adjusted, dollars; 2000–
//! cache/Metro_zori.csv   rents: the typical asking rent (single-family,
//!                        condos and apartments), smoothed, dollars a month;
//!                        2015–
//! ```
//!
//! Each file is a row per region (the United States first, then metros by
//! size) and a column per month. `read` reads one; zillow-fetch (the `fetch`
//! feature) downloads them.

use std::error::Error;
use std::path::PathBuf;

use chrono::{Datelike, NaiveDate};

/// The files: (name in the cache, its path under `BASE_URL`).
pub const FILES: [(&str, &str); 4] = [
    ("Metro_zhvi", "zhvi/Metro_zhvi_uc_sfrcondo_tier_0.33_0.67_sm_sa_month.csv"),
    ("Metro_zori", "zori/Metro_zori_uc_sfrcondomfr_sm_month.csv"),
    // Affordability: the mortgage payment on the typical home (20% down) as
    // a share of the median household income, 2012-; the typical rent as a
    // share of the median renter household's, 2015-. Fractions.
    ("Metro_own_affordability", "new_homeowner_affordability/Metro_new_homeowner_affordability_downpayment_0.20_uc_sfrcondo_tier_0.33_0.67_sm_sa_month.csv"),
    ("Metro_rent_affordability", "new_renter_affordability/Metro_new_renter_affordability_uc_sfrcondomfr_sm_sa_month.csv"),
];

pub const BASE_URL: &str = "https://files.zillowstatic.com/research/public_csvs/";

/// The cache: cache/ next to this crate's manifest.
pub fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache")
}

/// One region's monthly values.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub id: u64,
    /// "United States", "New York, NY".
    pub name: String,
    /// "country", "msa".
    pub kind: String,
    /// 0 for the country, then by population.
    pub size_rank: u32,
    /// Each month (its first day) with a value.
    pub values: Vec<(NaiveDate, f64)>,
}

/// A CSV line's fields, with double-quoted ones ("New York, NY") whole.
fn fields(line: &str) -> Vec<String> {
    let (mut out, mut field, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => { field.push('"'); chars.next(); }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    out.push(field);
    out
}

/// A Zillow file's regions. Month columns are the month's last day
/// ("2015-01-31"); read as its first.
pub fn parse(csv: &str) -> Result<Vec<Region>, Box<dyn Error>> {
    let mut lines = csv.lines();
    let header = fields(lines.next().ok_or("empty file")?);
    let col = |name: &str| header.iter().position(|h| h == name).ok_or_else(|| format!("no {} column", name));
    let (id, rank, name, kind) = (col("RegionID")?, col("SizeRank")?, col("RegionName")?, col("RegionType")?);
    let months: Vec<(usize, NaiveDate)> = header.iter().enumerate()
        .filter_map(|(i, h)| NaiveDate::parse_from_str(h, "%Y-%m-%d").ok().map(|d| (i, d.with_day(1).unwrap())))
        .collect();
    let mut regions = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let f = fields(line);
        regions.push(Region {
            id: f[id].parse()?,
            name: f[name].clone(),
            kind: f[kind].clone(),
            size_rank: f[rank].parse()?,
            values: months.iter().filter_map(|&(i, d)| Some((d, f.get(i)?.parse::<f64>().ok()?))).collect(),
        });
    }
    Ok(regions)
}

/// A cached file's regions, by its name in `FILES` ("Metro_zhvi").
pub fn read(name: &str) -> Result<Vec<Region>, Box<dyn Error>> {
    let path = cache_dir().join(format!("{}.csv", name));
    let csv = std::fs::read_to_string(&path).map_err(|e| format!("{}: {} (run zillow-fetch)", path.display(), e))?;
    parse(&csv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_regions_and_months() {
        let csv = "RegionID,SizeRank,RegionName,RegionType,StateName,2015-01-31,2015-02-28\n\
                   102001,0,United States,country,,1119.86,1126.10\n\
                   394913,1,\"New York, NY\",msa,NY,2173.35,\n";
        let r = parse(csv).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].name, "New York, NY");
        assert_eq!(r[1].kind, "msa");
        assert_eq!(r[0].values, vec![(NaiveDate::from_ymd_opt(2015, 1, 1).unwrap(), 1119.86),
                                     (NaiveDate::from_ymd_opt(2015, 2, 1).unwrap(), 1126.10)]);
        // A blank month is left out.
        assert_eq!(r[1].values.len(), 1);
    }
}
