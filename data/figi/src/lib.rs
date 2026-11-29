//! OpenFIGI's mapping from ISINs to what they trade as in the US: the
//! composite ticker ("NVDA", "BRK/B"), name and security type, cached as one
//! JSON file (`cache/isin.json`), an ISIN to its answer; `None` where
//! OpenFIGI has no US listing for it (most bonds), so it isn't asked again.
//!
//! The API (<https://www.openfigi.com/api>): POST /v3/mapping, a job per
//! identifier, ten jobs a request and 25 requests a minute without a key.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What an ISIN trades as in the US.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub ticker: String,
    pub name: String,
    pub security_type: String,
}

/// ISIN to its US listing, or None where OpenFIGI has none.
pub type Map = BTreeMap<String, Option<Listing>>;

/// The cache: cache/ next to this crate's manifest.
pub fn cache_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache").join("isin.json")
}

/// The cached map; empty if nothing has been fetched.
pub fn read() -> Result<Map, Box<dyn Error>> {
    match std::fs::read_to_string(cache_path()) {
        Ok(s) => Ok(serde_json::from_str(&s)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn write(map: &Map) -> Result<(), Box<dyn Error>> {
    let path = cache_path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(map)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// One job's answer, as OpenFIGI gives it.
#[derive(Deserialize)]
pub struct Answer {
    #[serde(default)]
    pub data: Vec<Figi>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Figi {
    pub ticker: Option<String>,
    pub name: Option<String>,
    pub security_type: Option<String>,
}

/// The listing an answer names: its first result with a ticker.
pub fn listing(answer: &Answer) -> Option<Listing> {
    answer.data.iter().find_map(|f| Some(Listing {
        ticker: f.ticker.clone()?,
        name: f.name.clone().unwrap_or_default(),
        security_type: f.security_type.clone().unwrap_or_default(),
    }))
}

#[cfg(feature = "fetch")]
pub mod fetch {
    use super::*;

    /// Maps up to ten ISINs to their US composite listings.
    pub fn map(client: &reqwest::blocking::Client, isins: &[String]) -> Result<Vec<Option<Listing>>, Box<dyn Error>> {
        let jobs: Vec<serde_json::Value> = isins.iter()
            .map(|i| serde_json::json!({"idType": "ID_ISIN", "idValue": i, "exchCode": "US"})).collect();
        let answers: Vec<Answer> = client.post("https://api.openfigi.com/v3/mapping")
            .json(&jobs).send()?.error_for_status()?.json()?;
        Ok(answers.iter().map(listing).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer() {
        let a: Vec<Answer> = serde_json::from_str(r#"[{"data":[{"figi":"BBG000BBJQV0","name":"NVIDIA CORP","ticker":"NVDA","exchCode":"US","securityType":"Common Stock"}]},{"warning":"No identifier found."}]"#).unwrap();
        assert_eq!(listing(&a[0]).unwrap().ticker, "NVDA");
        assert_eq!(listing(&a[1]), None);
    }
}
