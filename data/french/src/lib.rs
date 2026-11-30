//! Kenneth French's factors on the server: french-fetch downloads them into
//! cache/, and `factors` reads them from there, both through lib's
//! equities::sources::french (where they're published, and how they're
//! read):
//!
//! ```text
//! cache/F-F_Research_Data_5_Factors_2x3.csv   Mkt-RF SMB HML RMW CMA RF
//! cache/F-F_Momentum_Factor.csv               Mom
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;

use chrono::NaiveDate;
use equities::sources::french::{self, Factors, FILES};

/// The cache: cache/ next to this crate's manifest.
pub fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache")
}

/// The months both files have, from the cache.
pub fn factors() -> Result<BTreeMap<NaiveDate, Factors>, Box<dyn Error>> {
    let read = |name: &str| -> Result<String, Box<dyn Error>> {
        let path = cache_dir().join(format!("{}.csv", name));
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {} (run french-fetch)", path.display(), e).into())
    };
    Ok(french::factors(&read(FILES[0].0)?, &read(FILES[1].0)?)?)
}
