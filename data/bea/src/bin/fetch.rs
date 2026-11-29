//! Download BEA's regional price parities and real personal income into
//! bea/cache (each table's CSV, as published).
//!
//!     bea-fetch

use std::error::Error;
use std::io::Read;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = bea::cache_dir();
    std::fs::create_dir_all(&dir)?;
    // BEA refuses requests without a browser's user agent.
    let http = reqwest::blocking::Client::builder().user_agent("Mozilla/5.0 (equities bea-fetch)").build()?;
    let mut zips = std::collections::HashMap::new();
    for (table, zip, prefix) in bea::TABLES {
        if !zips.contains_key(zip) {
            let bytes = http.get(format!("{}{}", bea::BASE_URL, zip)).send()?.error_for_status()?.bytes()?;
            zips.insert(zip, bytes.to_vec());
        }
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zips[zip].clone()))?;
        let name = archive.file_names().find(|n| n.starts_with(prefix) && n.ends_with(".csv"))
            .ok_or_else(|| format!("{}: no {}*.csv", zip, prefix))?.to_string();
        let mut csv = String::new();
        archive.by_name(&name)?.read_to_string(&mut csv)?;
        let rows = bea::parse(&csv)?;
        std::fs::write(dir.join(format!("{}.csv", table)), &csv)?;
        eprintln!("{}: {} rows ({}), {} to {}", table, rows.len(), name,
            rows.iter().flat_map(|r| r.values.first()).map(|v| v.0).min().unwrap_or(0),
            rows.iter().flat_map(|r| r.values.last()).map(|v| v.0).max().unwrap_or(0));
    }
    Ok(())
}
