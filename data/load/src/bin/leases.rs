//! Landlords' asking rents by lease term into Postgres (lease_property,
//! lease_quote): every property page data/leases/fetch.sh has cached
//! (cache/eqr/<date>/<market>/<neighborhood>/<property>.html) and
//! fetch-avb.sh (cache/avb/<date>/<state>/<city>/<community>/<unit>.html)
//! and fetch-udr.sh (cache/udr/<date>/<market>/<city>/<property>/), read by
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
    // Essex: cache/ess/<date>/essex.tsv, what a browser read from its API
    // (lib's essex_lines); the listings link to each property's pricing.
    for day in std::fs::read_dir(dir.join("ess")).into_iter().flatten().flatten() {
        let Ok(snapshot) = NaiveDate::parse_from_str(&day.file_name().to_string_lossy(), "%Y-%m-%d") else { continue };
        let Ok(text) = std::fs::read_to_string(day.path().join("essex.tsv")) else { continue };
        let (mut properties, mut quotes) = (0, 0);
        let mut tx = db.transaction()?;
        for (path, p, page_quotes) in leases::essex_lines(&text) {
            let url = format!("https://www.essexapartmenthomes.com{}/", path);
            properties += tx.execute("INSERT INTO lease_property (source, url, name, address, city, state, zip, latitude, longitude)
                                      VALUES ('ess', $1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                &[&url, &p.name, &p.address, &p.city, &p.state, &p.zip, &p.latitude, &p.longitude])?;
            for q in page_quotes {
                quotes += tx.execute("INSERT INTO lease_quote (source, url, snapshot, unit, bedrooms, sqft, available, months, price, furnished)
                                      VALUES ('ess', $1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT DO NOTHING",
                    &[&url, &snapshot, &q.unit, &(q.bedrooms as i32), &q.sqft, &q.available, &(q.months as i32), &q.price, &q.furnished])?;
            }
        }
        tx.commit()?;
        eprintln!("ess {}: {} new properties, {} quotes", snapshot, properties, quotes);
    }
    for source in ["eqr", "avb", "udr"] {
        for day in std::fs::read_dir(dir.join(source)).into_iter().flatten().flatten() {
            let Ok(snapshot) = NaiveDate::parse_from_str(&day.file_name().to_string_lossy(), "%Y-%m-%d") else { continue };
            let mut files = Vec::new();
            pages(&day.path(), &mut files);
            files.sort();
            let (mut properties, mut quotes) = (0, 0);
            let mut tx = db.transaction()?;
            for file in files {
                let rel = file.strip_prefix(day.path())?.with_extension("");
                let html = std::fs::read_to_string(&file).unwrap_or_default();
                // The property's page, and its quotes, each named by unit.
                let (url, property, page_quotes) = match source {
                    // <market>/<neighborhood>/<property>.html: a property page.
                    "eqr" => (format!("https://www.equityapartments.com/{}", rel.to_string_lossy()),
                              leases::eqr_property(&html), leases::eqr_page(&html)),
                    // <market>/<city>/<property>/pricing.html, read with its
                    // main.html beside it (where the property is).
                    "udr" => {
                        if rel.file_name().is_none_or(|n| n != "pricing") { continue }
                        let property = rel.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                        let main = std::fs::read_to_string(file.with_file_name("main.html")).unwrap_or_default();
                        (format!("https://www.udr.com/{}/", property), leases::udr_property(&html, &main), leases::udr_page(&html))
                    }
                    // <state>/<city>/<community>/<unit>.html: a unit's page,
                    // the unit named as its page is (…/apartment/<unit>/).
                    _ => {
                        let unit = rel.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let community = rel.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                        let quotes = leases::avb_unit(&html).into_iter().map(|q| leases::Quote { unit: unit.clone(), ..q }).collect();
                        (format!("https://www.avaloncommunities.com/{}/", community), leases::avb_property(&html), quotes)
                    }
                };
                let Some(p) = property else { continue };
                properties += tx.execute("INSERT INTO lease_property (source, url, name, address, city, state, zip, latitude, longitude)
                                          VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT DO NOTHING",
                    &[&source, &url, &p.name, &p.address, &p.city, &p.state, &p.zip, &p.latitude, &p.longitude])?;
                for q in page_quotes {
                    quotes += tx.execute("INSERT INTO lease_quote (source, url, snapshot, unit, bedrooms, sqft, available, months, price, furnished)
                                          VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT DO NOTHING",
                        &[&source, &url, &snapshot, &q.unit, &(q.bedrooms as i32), &q.sqft, &q.available, &(q.months as i32), &q.price, &q.furnished])?;
                }
            }
            tx.commit()?;
            eprintln!("{} {}: {} new properties, {} quotes", source, snapshot, properties, quotes);
        }
    }
    Ok(())
}
