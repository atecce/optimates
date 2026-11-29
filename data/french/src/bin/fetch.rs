//! Download the Fama-French factors from Kenneth French's data library into
//! french/cache (each ZIP's CSV, as published).
//!
//!     french-fetch

use std::error::Error;
use std::io::Read;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = french::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let http = reqwest::blocking::Client::builder().user_agent("equities-french-fetch").build()?;
    for (name, zip) in french::FILES {
        let bytes = http.get(format!("{}{}", french::BASE_URL, zip)).send()?.error_for_status()?.bytes()?;
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let mut csv = String::new();
        archive.by_index(0)?.read_to_string(&mut csv)?;
        let (columns, rows) = french::monthly(&csv);
        std::fs::write(dir.join(format!("{}.csv", name)), &csv)?;
        eprintln!("{}: {} months of {}, {} to {}", name, rows.len(), columns.join(" "),
            rows.first().map(|r| r.0.to_string()).unwrap_or_default(), rows.last().map(|r| r.0.to_string()).unwrap_or_default());
    }
    Ok(())
}
