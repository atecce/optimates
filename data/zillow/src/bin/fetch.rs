//! Download Zillow Research's metro home values and rents into
//! zillow/cache.
//!
//!     zillow-fetch

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = zillow::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let http = reqwest::blocking::Client::builder().user_agent("equities-zillow-fetch").build()?;
    for (name, path) in zillow::FILES {
        let csv = http.get(format!("{}{}", zillow::BASE_URL, path)).send()?.error_for_status()?.text()?;
        let regions = zillow::parse(&csv)?;
        std::fs::write(dir.join(format!("{}.csv", name)), &csv)?;
        let months = regions.first().map(|r| r.values.len()).unwrap_or(0);
        eprintln!("{}: {} regions, {} months ({} to {})", name, regions.len(), months,
            regions.first().and_then(|r| r.values.first()).map(|v| v.0.to_string()).unwrap_or_default(),
            regions.first().and_then(|r| r.values.last()).map(|v| v.0.to_string()).unwrap_or_default());
    }
    Ok(())
}
