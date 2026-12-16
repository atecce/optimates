//! Inside Airbnb's listings into Postgres (airbnb_listing): every snapshot
//! data/insideairbnb/fetch.sh has cached (cache/<state>/<city>/<date>/
//! listings.csv.gz), one row per listing, as scraped, and where each is
//! (airbnb_location), for the map. A snapshot already loaded is skipped.
//!
//!     load-insideairbnb [CACHE]      # default: data/insideairbnb/cache

use std::error::Error;
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use postgres::{Client, NoTls};

fn snapshots(dir: &Path) -> Vec<(String, String, NaiveDate, PathBuf)> {
    let mut out = Vec::new();
    let read = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    for state in read(dir) {
        for city in read(&state) {
            for date in read(&city) {
                let file = date.join("listings.csv.gz");
                let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if let (true, Ok(d)) = (file.exists(), NaiveDate::parse_from_str(&name(&date), "%Y-%m-%d")) {
                    out.push((name(&state), name(&city), d, file));
                }
            }
        }
    }
    out.sort();
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args().nth(1).map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../insideairbnb/cache"));
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    for (state, city, snapshot, file) in snapshots(&dir) {
        let mut loaded = |table: &str| -> Result<bool, postgres::Error> {
            Ok(db.query_opt(&format!("SELECT 1 FROM {} WHERE snapshot = $1 AND state = $2 AND city = $3 LIMIT 1", table), &[&snapshot, &state, &city])?.is_some())
        };
        let (listings, locations) = (!loaded("airbnb_listing")?, !loaded("airbnb_location")?);
        if !listings && !locations {
            continue;
        }
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(&file)?).read_to_string(&mut text)?;
        let mut r = csv::Reader::from_reader(text.as_bytes());
        let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
        let col = |n: &str| header.iter().position(|h| h == n);
        let (id, room, price, min, max, avail, reviews, occ, license) = (col("id"), col("room_type"), col("price"), col("minimum_nights"),
            col("maximum_nights"), col("availability_365"), col("number_of_reviews_ltm"), col("estimated_occupancy_l365d"), col("license"));
        let (name, lat, lon) = (col("name"), col("latitude"), col("longitude"));
        let Some(id) = id else { eprintln!("{}: no id column", file.display()); continue };
        let mut tx = db.transaction()?;
        let mut n = 0;
        for rec in r.records().flatten() {
            let get = |c: Option<usize>| c.and_then(|i| rec.get(i)).unwrap_or("").trim().to_string();
            let int = |c: Option<usize>| get(c).parse::<i32>().ok();
            let Ok(listing) = get(Some(id)).parse::<i64>() else { continue };
            let price = get(price).replace(['$', ','], "").parse::<f64>().ok();
            let licensed = !get(license).is_empty();
            if listings {
                tx.execute("INSERT INTO airbnb_listing (snapshot, state, city, id, room_type, price, minimum_nights, maximum_nights, availability_365, reviews_ltm, occupancy_l365d, licensed)
                            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) ON CONFLICT DO NOTHING",
                    &[&snapshot, &state, &city, &listing, &get(room), &price, &int(min), &int(max), &int(avail), &int(reviews), &int(occ), &licensed])?;
            }
            if let (true, Ok(la), Ok(lo)) = (locations, get(lat).parse::<f64>(), get(lon).parse::<f64>()) {
                tx.execute("INSERT INTO airbnb_location (snapshot, state, city, id, name, latitude, longitude) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
                    &[&snapshot, &state, &city, &listing, &get(name), &la, &lo])?;
            }
            n += 1;
        }
        tx.commit()?;
        eprintln!("{}/{} {}: {} listings", state, city, snapshot, n);
    }
    Ok(())
}
