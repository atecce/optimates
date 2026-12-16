//! HUD's Fair Market Rents into Postgres (hud_fmr): every metro area's
//! reply data/hud/fetch.sh cached (cache/fmr/<year>/<entity>.json), the
//! metro's rents by bedrooms, or each ZIP's where HUD sets them by ZIP.
//! A year and area already loaded are skipped.
//!
//!     load-hud [CACHE]      # default: data/hud/cache

use std::error::Error;
use std::path::{Path, PathBuf};

use postgres::{Client, NoTls};
use serde_json::Value;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args().nth(1).map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../hud/cache")).join("fmr");
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut years: Vec<PathBuf> = std::fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    years.sort();
    for ydir in years {
        let Ok(year) = ydir.file_name().unwrap_or_default().to_string_lossy().parse::<i32>() else { continue };
        let (mut areas, mut rows) = (0, 0);
        let mut tx = db.transaction()?;
        for f in std::fs::read_dir(&ydir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
            let entity = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if tx.query_opt("SELECT 1 FROM hud_fmr WHERE year = $1 AND entity = $2 LIMIT 1", &[&year, &entity])?.is_some() { continue }
            let Ok(v) = serde_json::from_slice::<Value>(&std::fs::read(&f)?) else { continue };
            let data = &v["data"];
            let name = data["area_name"].as_str().or(data["metro_name"].as_str()).unwrap_or("").to_string();
            // A metro's rents, or a list of its ZIPs' (Small Area FMRs).
            let list: Vec<&Value> = match &data["basicdata"] {
                Value::Array(a) => a.iter().collect(),
                o @ Value::Object(_) => vec![o],
                _ => continue,
            };
            let n = |b: &Value, k: &str| b[k].as_f64();
            for b in list {
                let zip = b["zip_code"].as_str().filter(|z| !z.eq_ignore_ascii_case("MSA level")).unwrap_or("").to_string();
                rows += tx.execute("INSERT INTO hud_fmr (year, entity, area_name, zip, efficiency, one_bedroom, two_bedroom, three_bedroom, four_bedroom)
                                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT DO NOTHING",
                    &[&year, &entity, &name, &zip, &n(b, "Efficiency"), &n(b, "One-Bedroom"), &n(b, "Two-Bedroom"), &n(b, "Three-Bedroom"), &n(b, "Four-Bedroom")])?;
            }
            areas += 1;
        }
        tx.commit()?;
        eprintln!("{}: {} areas, {} rows", year, areas, rows);
    }
    Ok(())
}
