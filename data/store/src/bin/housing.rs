//! Housing beside stocks, into Postgres beside FRED's series (fred_series,
//! fred_observation), so the API's Macro serves them, as store-rstar does
//! the New York Fed's r*:
//!
//!     store-housing [N]   # the N largest metros, 50
//!
//! From the zillow cache (zillow-fetch), by size, the country first (0)
//! then the metros (1..N), each titled with its name ("San Jose, CA"):
//!
//!   ZILLOW_ZHVI_<rank>   the typical home's value, dollars, monthly
//!   ZILLOW_ZORI_<rank>   the typical asking rent, dollars a month, monthly
//!   ZILLOW_OWN_<rank>    the mortgage payment on the typical home (20% down)
//!                        as a percent of the median household income
//!   ZILLOW_RENT_<rank>   the typical rent as a percent of the median renter
//!                        household's income
//!
//! From the macrohistory cache (macrohistory-fetch), each country's real
//! total returns a year (percent, dated January 1st), titled with its name:
//!
//!   JST_HOUSING_<ISO>    housing's
//!   JST_EQUITY_<ISO>     equities'
//!
//! And each country's money since 1870, as levels: JST_MONEY_<ISO> (broad
//! money), JST_NARROWM_<ISO> (narrow; about the monetary base for the US),
//! JST_GDP_<ISO> (nominal), JST_CPI_<ISO>, JST_STIR_<ISO> (the short rate,
//! percent) and JST_PEG_<ISO> (1 in years of a fixed exchange rate: the
//! gold standard, Bretton Woods).
//!
//! From the bea cache (bea-fetch), annual, dated January 1st: each Zillow
//! metro's price level (US = 100), all items and housing (BEA_RPP_<rank>,
//! BEA_RPPHOUSING_<rank>); and each state's, by its FIPS code (00 the
//! country), titled with its name: BEA_STATE_RPP_<st>, _RPPHOUSING_, its
//! metropolitan and nonmetropolitan portions' (_METRO_, _RURAL_), and real
//! personal income per person, in 2017 dollars at its own prices
//! (_REALPCI_).

use std::collections::HashMap;
use std::error::Error;

use chrono::NaiveDate;

fn main() -> Result<(), Box<dyn Error>> {
    let n: usize = std::env::args().nth(1).map(|a| a.parse()).transpose()?.unwrap_or(50);
    let mut out: Vec<(String, String, Vec<(NaiveDate, f64)>)> = Vec::new();
    // The Zillow metros by rank, for BEA's.
    let mut names: Vec<(usize, String)> = Vec::new();

    // Zillow: the regions with both values and rents, by size.
    let values: HashMap<u64, zillow::Region> = zillow::read("Metro_zhvi")?.into_iter().map(|r| (r.id, r)).collect();
    let mut rents = zillow::read("Metro_zori")?;
    let own: HashMap<u64, zillow::Region> = zillow::read("Metro_own_affordability")?.into_iter().map(|r| (r.id, r)).collect();
    let renting: HashMap<u64, zillow::Region> = zillow::read("Metro_rent_affordability")?.into_iter().map(|r| (r.id, r)).collect();
    rents.sort_by_key(|r| r.size_rank);
    for (rank, rent) in rents.into_iter().filter(|r| values.contains_key(&r.id)).take(n + 1).enumerate() {
        let value = &values[&rent.id];
        out.push((format!("ZILLOW_ZHVI_{}", rank), rent.name.clone(), value.values.clone()));
        out.push((format!("ZILLOW_ZORI_{}", rank), rent.name.clone(), rent.values.clone()));
        for (id, aff) in [("OWN", &own), ("RENT", &renting)] {
            if let Some(a) = aff.get(&rent.id) {
                out.push((format!("ZILLOW_{}_{}", id, rank), rent.name.clone(),
                          a.values.iter().map(|&(d, v)| (d, 100.0 * v)).collect()));
            }
        }
        names.push((rank, rent.name.clone()));
    }

    // BEA: price levels (US = 100) and real income, a year each, dated
    // January 1st. By year as (date, value).
    let yearly = |row: &bea::Row| -> Vec<(NaiveDate, f64)> {
        // BEA writes 0 where there is nothing to measure (New Jersey has no
        // nonmetropolitan portion): left out.
        row.values.iter().filter(|(_, v)| *v > 0.0).filter_map(|&(y, v)| Some((NaiveDate::from_ymd_opt(y, 1, 1)?, v))).collect()
    };
    // The Zillow metros' price levels, all items and housing, by rank: BEA's
    // metro of the same name ("New York, NY"); the country's for rank 0.
    let metros = bea::read("MARPP")?;
    let mut unmatched = Vec::new();
    for (rank, name) in &names {
        let found: Vec<&bea::Row> = metros.iter()
            .filter(|r| if *rank == 0 { r.fips == "00000" } else { bea::short_metro_name(&r.name) == *name })
            .collect();
        if found.is_empty() { unmatched.push(name.clone()) }
        for (id, line) in [("BEA_RPP", 1), ("BEA_RPPHOUSING", 3)] {
            if let Some(row) = found.iter().find(|r| r.line == line) {
                out.push((format!("{}_{}", id, rank), name.clone(), yearly(row)));
            }
        }
    }
    if !unmatched.is_empty() { eprintln!("no BEA metro for: {}", unmatched.join("; ")) }
    // The states (and DC, and the country, 00): price levels, all items and
    // housing; their metropolitan and nonmetropolitan portions'; real
    // income per person (2017 dollars, adjusted for the state's prices).
    let (states, portions, income) = (bea::read("SARPP")?, bea::read("PARPP")?, bea::read("SARPI")?);
    for s in states.iter().filter(|r| r.line == 1 && r.fips.ends_with("000")) {
        let st = &s.fips[..2];
        let name = s.name.trim_end_matches(" *").to_string();
        let mut put = |id: &str, row: Option<&bea::Row>| if let Some(row) = row {
            out.push((format!("BEA_STATE_{}_{}", id, st), name.clone(), yearly(row)));
        };
        put("RPP", Some(s));
        put("RPPHOUSING", states.iter().find(|r| r.fips == s.fips && r.line == 3));
        put("METRO", portions.iter().find(|r| r.fips == format!("{}998", st) && r.line == 1));
        put("RURAL", portions.iter().find(|r| r.fips == format!("{}999", st) && r.line == 1));
        put("REALPCI", income.iter().find(|r| r.fips == s.fips && r.line == 2));
    }

    // JST: real total returns, the year's nominal deflated by its inflation.
    let mut years = macrohistory::read()?;
    years.sort_by(|a, b| (&a.iso, a.year).cmp(&(&b.iso, b.year)));
    let mut jst: HashMap<(String, &str), (String, Vec<(NaiveDate, f64)>)> = HashMap::new();
    for w in years.windows(2) {
        let (prev, y) = (&w[0], &w[1]);
        if prev.iso != y.iso || prev.year + 1 != y.year { continue }
        let (Some(c0), Some(c1)) = (prev.get("cpi"), y.get("cpi")) else { continue };
        let Some(day) = NaiveDate::from_ymd_opt(y.year, 1, 1) else { continue };
        for (kind, column) in [("HOUSING", "housing_tr"), ("EQUITY", "eq_tr")] {
            // Both assets, or neither: the charts compare them year for year.
            let (Some(h), Some(e)) = (y.get("housing_tr"), y.get("eq_tr")) else { continue };
            let nominal = if column == "housing_tr" { h } else { e };
            let real = (1.0 + nominal) / (c1 / c0) - 1.0;
            jst.entry((y.iso.clone(), kind)).or_insert_with(|| (y.country.clone(), Vec::new())).1.push((day, 100.0 * real));
        }
    }
    // Money since 1870, for the Money screen: each country's levels as the
    // database gives them (local currency, billions; the index for prices),
    // dated January 1st of their year. For the US, narrow money is about
    // the monetary base.
    for (kind, column) in [("MONEY", "money"), ("NARROWM", "narrowm"), ("GDP", "gdp"), ("CPI", "cpi"),
                           ("STIR", "stir"), ("PEG", "peg")] {
        for y in &years {
            let (Some(v), Some(day)) = (y.get(column), NaiveDate::from_ymd_opt(y.year, 1, 1)) else { continue };
            jst.entry((y.iso.clone(), kind)).or_insert_with(|| (y.country.clone(), Vec::new())).1.push((day, v));
        }
    }
    let mut jst: Vec<_> = jst.into_iter().collect();
    jst.sort_by(|a, b| a.0.cmp(&b.0));
    for ((iso, kind), (country, points)) in jst {
        out.push((format!("JST_{}_{}", kind, iso), country, points));
    }

    let mut store = store::Store::connect(&store::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    for (id, title, points) in &out {
        let series = fred::Series { id: id.clone(), observations: points.iter()
            .map(|&(date, v)| fred::Observation { date, value: Some(v) }).collect() };
        store.write_fred(&series, Some(title))?;
    }
    eprintln!("{} series written ({} Zillow, {} JST)", out.len(),
        out.iter().filter(|s| s.0.starts_with("ZILLOW")).count(), out.iter().filter(|s| s.0.starts_with("JST")).count());
    Ok(())
}
