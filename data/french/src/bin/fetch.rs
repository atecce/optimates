//! Download the Fama-French factors from Kenneth French's data library into
//! french/cache (each ZIP's CSV, as published), read with lib's
//! equities::sources::french.
//!
//!     french-fetch

use std::error::Error;

use equities::sources::french::{csv_from_zip, monthly, url, FILES};

fn main() -> Result<(), Box<dyn Error>> {
    let dir = french::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let http = reqwest::blocking::Client::builder().user_agent("equities-french-fetch").build()?;
    for (name, zip) in FILES {
        let bytes = http.get(url(zip)).send()?.error_for_status()?.bytes()?;
        let csv = csv_from_zip(&bytes)?;
        let (columns, rows) = monthly(&csv);
        std::fs::write(dir.join(format!("{}.csv", name)), &csv)?;
        eprintln!("{}: {} months of {}, {} to {}", name, rows.len(), columns.join(" "),
            rows.first().map(|r| r.0.to_string()).unwrap_or_default(), rows.last().map(|r| r.0.to_string()).unwrap_or_default());
    }
    Ok(())
}
