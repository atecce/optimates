//! The apps' library: equities, and the local store the devices keep
//! (equities/sqlite), as one static library for uniffi. equities' own
//! exports come with it; this adds the store: open it in the app's
//! container, bring a company up to date from EDGAR through the app's
//! `Http`, and read its series (LRU.md: the device's cache).

use std::sync::{Arc, Mutex};

use equities::item::Source;
use equities::local::{latest, reported, series, LocalSeries};
use equities::sources::edgar::sync::sync_issuer;
use equities::sources::Http;
use equities::store::Store;
use equities::{Issuer, Ticker};
use sqlite::SqliteStore;

uniffi::setup_scaffolding!();

pub use equities;

/// Why the local store couldn't do what was asked.
#[derive(Debug, uniffi::Error)]
pub enum LocalError {
    Store { message: String },
    Sync { message: String },
    /// The company isn't in the local store: sync it first.
    NotKept { ticker: String },
}

impl std::fmt::Display for LocalError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LocalError::Store { message } => write!(f, "the local store: {}", message),
            LocalError::Sync { message } => write!(f, "syncing: {}", message),
            LocalError::NotKept { ticker } => write!(f, "{} isn't kept on this device", ticker),
        }
    }
}

impl std::error::Error for LocalError {}

fn store_error(e: impl std::fmt::Display) -> LocalError {
    LocalError::Store { message: e.to_string() }
}

/// Hears a sync's progress, a line per filing read.
#[uniffi::export(with_foreign)]
pub trait SyncProgress: Send + Sync {
    fn line(&self, text: String);
}

/// What a sync did.
#[derive(Clone, Debug, uniffi::Record)]
pub struct SyncSummary {
    pub name: String,
    pub filings: u32,
    pub without_statements: u32,
    pub facts: u32,
    pub failures: Vec<String>,
}

/// The device's store of companies: a SQLite file in the app's container.
#[derive(uniffi::Object)]
pub struct LocalStore {
    store: Mutex<SqliteStore>,
}

#[uniffi::export]
impl LocalStore {
    /// Open (or create) the store at `path`.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<LocalStore>, LocalError> {
        Ok(Arc::new(LocalStore { store: Mutex::new(SqliteStore::open(&path).map_err(store_error)?) }))
    }

    /// Whether `ticker`'s company is kept here.
    pub fn has(&self, ticker: String) -> Result<bool, LocalError> {
        Ok(self.store.lock().unwrap().listing(&ticker.to_uppercase()).map_err(store_error)?.is_some())
    }

    /// Bring `ticker`'s company up to date from EDGAR through `http`, with
    /// `contact` as the User-Agent the SEC asks for. Blocks while it
    /// fetches (a first sync, a minute or two): call it off the main thread.
    pub fn sync_edgar(&self, http: Arc<dyn Http>, contact: String, ticker: String,
                      progress: Arc<dyn SyncProgress>) -> Result<SyncSummary, LocalError> {
        let mut store = self.store.lock().unwrap();
        let s = sync_issuer(http, &mut *store, &contact, &ticker.to_uppercase(), &mut |line| progress.line(line.to_string()))
            .map_err(|message| LocalError::Sync { message })?;
        Ok(SyncSummary { name: s.name, filings: s.filings as u32, without_statements: s.without_statements as u32,
                         facts: s.facts as u32, failures: s.failures })
    }

    /// `ticker`'s series kept here: each item of `items` ("Revenue") in each
    /// of `periods` ("3m", "12m", "pit") that has data, as the API serves
    /// them (equities::local).
    pub fn series(&self, ticker: String, items: Vec<String>, periods: Vec<String>) -> Result<Vec<LocalSeries>, LocalError> {
        let ticker = ticker.to_uppercase();
        let mut store = self.store.lock().unwrap();
        let listing = store.listing(&ticker).map_err(store_error)?.ok_or(LocalError::NotKept { ticker: ticker.clone() })?;
        let issuer = store.issuer(listing.issuer_id).map_err(store_error)?.ok_or(LocalError::NotKept { ticker: ticker.clone() })?;
        let Some(cik) = issuer.cik else { return Err(LocalError::NotKept { ticker }) };
        let reports = store.reports(issuer.id, "edgar").map_err(store_error)?;
        let read = latest(reported(Ticker::new(&ticker), Issuer::Sec(cik as u64), Source::Edgar, reports));
        Ok(series(&read, &items, &periods))
    }
}
