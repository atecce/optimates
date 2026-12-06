//! What fetches, as the apps call it: `async` methods whose work runs on a
//! thread of Rust's own, so no Swift thread waits on the network (the
//! foreign `Http` is called from Rust's thread, never Swift's). And `keep`,
//! the device's routine after a visit, in the background: the company
//! brought up to date from its register, its prices, the visit counted,
//! the store kept under budget.

use std::sync::Arc;

use equities::sources::Http;
use equities::valuation::Market;

use crate::models::ModelValue;
use crate::{LocalError, LocalStore, SyncProgress, SyncSummary};

/// `work` on a thread of its own, awaited without blocking the caller's
/// (any executor, uniffi's foreign one included: a oneshot channel wakes it).
async fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || { let _ = tx.send(work()); });
    rx.await.expect("the worker thread ended without an answer")
}

/// Days of EDINET's day lists read on a visit: the index reaches back a
/// little each time, so a Tokyo company's history fills in.
const EDINET_DAYS_A_VISIT: u32 = 60;

#[uniffi::export]
impl LocalStore {
    /// Bring `ticker`'s company up to date from its register (EDGAR, MOPS,
    /// or EDINET from the index with `edinet_key`).
    pub async fn sync(self: Arc<Self>, http: Arc<dyn Http>, contact: String, edinet_key: Option<String>, ticker: String,
                      progress: Arc<dyn SyncProgress>) -> Result<SyncSummary, LocalError> {
        background(move || self.sync_now(http, contact, edinet_key, ticker, progress)).await
    }

    /// Bring `ticker`'s prices up to date from Tiingo with `key`.
    pub async fn sync_prices(self: Arc<Self>, http: Arc<dyn Http>, key: String, ticker: String) -> Result<u32, LocalError> {
        background(move || self.sync_prices_now(http, key, ticker)).await
    }

    /// `ticker`'s daily market values from what's kept (FRED's series
    /// fetched through `http`).
    pub async fn market(self: Arc<Self>, http: Arc<dyn Http>, ticker: String) -> Result<Vec<Market>, LocalError> {
        background(move || self.market_now(http, ticker)).await
    }

    /// Read up to `days` of EDINET's day lists not yet indexed, newest first.
    pub async fn index_edinet(self: Arc<Self>, http: Arc<dyn Http>, key: String, days: u32) -> Result<u32, LocalError> {
        background(move || self.index_edinet_now(http, key, days)).await
    }

    /// `ticker` valued by each model of `published`.
    pub async fn model_values(self: Arc<Self>, http: Arc<dyn Http>, published: String, ticker: String) -> Result<Vec<ModelValue>, LocalError> {
        background(move || self.model_values_now(http, published, ticker)).await
    }

    /// After a visit to `ticker`'s screen, in the background: the EDINET
    /// index reaching back a little (a Tokyo listing, with `edinet_key`),
    /// the company brought up to date from its register (only what it
    /// lacks), its prices with `tiingo_key` (a US listing; Tiingo has no
    /// others), the visit counted, and the store kept under `budget` bytes.
    /// Each step's failure (offline, a limit reached) leaves the rest to go
    /// on. Returns the names of companies the budget dropped.
    pub async fn keep(self: Arc<Self>, http: Arc<dyn Http>, contact: String, edinet_key: Option<String>,
                      tiingo_key: Option<String>, ticker: String, budget: u64) -> Vec<String> {
        background(move || {
            let ticker = ticker.to_uppercase();
            let (tokyo, taipei) = (ticker.ends_with(".T"), ticker.ends_with(".TW"));
            if let (true, Some(key)) = (tokyo, edinet_key.clone()) {
                let _ = self.index_edinet_now(http.clone(), key, EDINET_DAYS_A_VISIT);
            }
            let _ = self.sync_now(http.clone(), contact, edinet_key, ticker.clone(), Arc::new(Quiet));
            if let (false, false, Some(key)) = (tokyo, taipei, tiingo_key) {
                let _ = self.sync_prices_now(http, key, ticker.clone());
            }
            let _ = self.visit(ticker);
            self.evict(budget).unwrap_or_default()
        }).await
    }
}

/// A sync's progress, unheard.
struct Quiet;

impl SyncProgress for Quiet {
    fn line(&self, _: String) {}
}
