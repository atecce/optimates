//! Download the Jordà-Schularick-Taylor Macrohistory Database into
//! macrohistory/cache.
//!
//!     macrohistory-fetch

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = macrohistory::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let http = reqwest::blocking::Client::builder().user_agent("equities-macrohistory-fetch").build()?;
    let bytes = http.get(macrohistory::URL).send()?.error_for_status()?.bytes()?.to_vec();
    let years = macrohistory::parse(bytes.clone())?;
    std::fs::write(dir.join(macrohistory::FILE), &bytes)?;
    let mut countries: Vec<&str> = years.iter().map(|y| y.iso.as_str()).collect();
    countries.sort();
    countries.dedup();
    eprintln!("{}: {} country-years, {} countries, {} to {}", macrohistory::FILE, years.len(), countries.len(),
        years.iter().map(|y| y.year).min().unwrap_or(0), years.iter().map(|y| y.year).max().unwrap_or(0));
    Ok(())
}
