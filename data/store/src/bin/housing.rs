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

use std::collections::HashMap;
use std::error::Error;

use chrono::NaiveDate;

fn main() -> Result<(), Box<dyn Error>> {
    let n: usize = std::env::args().nth(1).map(|a| a.parse()).transpose()?.unwrap_or(50);
    let mut out: Vec<(String, String, Vec<(NaiveDate, f64)>)> = Vec::new();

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
