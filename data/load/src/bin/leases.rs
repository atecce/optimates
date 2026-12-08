//! Landlords' asking rents by lease term into Postgres (lease_property,
//! lease_quote): every property page data/leases/fetch.sh has cached
//! (cache/eqr/<date>/<market>/<neighborhood>/<property>.html), read by
//! lib's equities::leases. Insert-only: a snapshot's quotes, once loaded,
//! stay as they were read.
//!
//!     load-leases [CACHE]      # default: data/leases/cache

use std::error::Error;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use equities::leases;
use postgres::{Client, NoTls};

/// Every .html file under `dir`.
fn pages(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { pages(&p, out) } else if p.extension().is_some_and(|x| x == "html") { out.push(p) }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args().nth(1).map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../leases/cache"));
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let eqr = dir.join("eqr");
    for day in std::fs::read_dir(&eqr)?.flatten() {
        let Ok(snapshot) = NaiveDate::parse_from_str(&day.file_name().to_string_lossy(), "%Y-%m-%d") else { continue };
        let mut files = Vec::new();
        pages(&day.path(), &mut files);
        files.sort();
        let (mut properties, mut quotes) = (0, 0);
        let mut tx = db.transaction()?;
        for file in files {
            let rel = file.strip_prefix(day.path())?.with_extension("");
            let url = format!("https://www.equityapartments.com/{}", rel.to_string_lossy());
            let html = std::fs::read_to_string(&file).unwrap_or_default();
            let Some(p) = leases::eqr_property(&html) else { continue };
            properties += tx.execute("INSERT INTO lease_property (source, url, name, address, city, state, zip, latitude, longitude)
                                      VALUES ('eqr', $1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                &[&url, &p.name, &p.address, &p.city, &p.state, &p.zip, &p.latitude, &p.longitude])?;
            for q in leases::eqr_page(&html) {
                quotes += tx.execute("INSERT INTO lease_quote (source, url, snapshot, unit, bedrooms, sqft, available, months, price, furnished)
                                      VALUES ('eqr', $1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT DO NOTHING",
                    &[&url, &snapshot, &q.unit, &(q.bedrooms as i32), &q.sqft, &q.available, &(q.months as i32), &q.price, &q.furnished])?;
            }
        }
        tx.commit()?;
        eprintln!("eqr {}: {} new properties, {} quotes", snapshot, properties, quotes);
    }
    Ok(())
}
