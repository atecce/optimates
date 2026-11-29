//! Maps ISINs to US tickers through OpenFIGI, caching the answers
//! (figi/cache/isin.json); ISINs already cached aren't asked again.
//!
//!     figi-fetch US67066G1040 US0378331005 ...
//!     psql -At -c "select distinct isin from fund_holding where asset_category = 'EC'" | figi-fetch -
//!
//! Without a key OpenFIGI allows 25 requests a minute, ten ISINs each.

use std::error::Error;
use std::io::BufRead;
use std::time::Duration;

fn main() -> Result<(), Box<dyn Error>> {
    let mut isins: Vec<String> = Vec::new();
    for a in std::env::args().skip(1) {
        if a == "-" {
            for line in std::io::stdin().lock().lines() {
                let l = line?.trim().to_string();
                if !l.is_empty() { isins.push(l) }
            }
        } else {
            isins.push(a);
        }
    }
    let mut map = figi::read()?;
    isins.sort();
    isins.dedup();
    isins.retain(|i| i.len() == 12 && !map.contains_key(i));
    eprintln!("{} ISINs to map", isins.len());
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60)).build()?;
    for (n, batch) in isins.chunks(10).enumerate() {
        match figi::fetch::map(&client, batch) {
            Ok(listings) => {
                for (isin, l) in batch.iter().zip(listings) {
                    map.insert(isin.clone(), l);
                }
            }
            Err(e) => {
                eprintln!("{}: {} (saving what's mapped)", batch[0], e);
                break;
            }
        }
        if n % 10 == 9 { figi::write(&map)?; eprintln!("{} mapped", map.len()) }
        // 25 requests a minute.
        std::thread::sleep(Duration::from_millis(2500));
    }
    figi::write(&map)?;
    println!("{} ISINs in the cache, {} with a US ticker", map.len(), map.values().filter(|l| l.is_some()).count());
    Ok(())
}
