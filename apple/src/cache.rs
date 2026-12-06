//! The device's cache (atecce/lib's equities LRU.md): the visits and marks
//! kept beside the companies (the device's habits, not observed data, so in
//! tables of their own, not equities' schema), each issuer's size, and
//! dropping what lib's rule (equities::lru::decide) says to.

use equities::lru::{decide, Cached};
use equities::store::Store as _;
use rusqlite::params;

use crate::{store_error, LocalError, LocalStore};

/// The budget on disk when none is set: about a hundred companies with
/// their prices.
pub const DEFAULT_BUDGET: u64 = 300 * 1024 * 1024;

/// Rough bytes a row takes, with its index entries: enough to rank by size
/// and keep to a budget, without asking SQLite page by page.
const FACT_BYTES: u64 = 160;
const FILING_BYTES: u64 = 200;
const PRICE_BYTES: u64 = 80;

/// The device's tables, made once.
pub fn prepare(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS visit (issuer_id integer NOT NULL, at integer NOT NULL);
         CREATE INDEX IF NOT EXISTS visit_issuer_idx ON visit (issuer_id, at);
         CREATE TABLE IF NOT EXISTS mark (issuer_id integer PRIMARY KEY, keep integer NOT NULL);")
}

/// A company's pin: whether the cache keeps it (highlighted), and the
/// user's mark, if any (true: kept whatever its rank; false: dropped first).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Pin {
    pub kept: bool,
    pub mark: Option<bool>,
}

impl LocalStore {
    fn issuer_id(&self, store: &mut sqlite::Store, ticker: &str) -> Result<i32, LocalError> {
        let ticker = ticker.to_uppercase();
        store.listing(&ticker).map_err(store_error)?.map(|l| l.issuer_id).ok_or(LocalError::NotKept { ticker })
    }

    /// Every issuer kept, as the rule sees it.
    fn cached(store: &sqlite::Store) -> Result<Vec<Cached>, LocalError> {
        let mut q = store.db.prepare(
            "SELECT i.id,
                    (SELECT max(at) FROM visit v WHERE v.issuer_id = i.id),
                    (SELECT at FROM visit v WHERE v.issuer_id = i.id ORDER BY at DESC LIMIT 1 OFFSET 1),
                    (SELECT count(*) FROM fact f WHERE f.issuer_id = i.id),
                    (SELECT count(*) FROM filing g WHERE g.issuer_id = i.id),
                    (SELECT count(*) FROM price p JOIN listing l USING (ticker) WHERE l.issuer_id = i.id),
                    (SELECT keep FROM mark m WHERE m.issuer_id = i.id)
             FROM issuer i").map_err(store_error)?;
        let rows = q.query_map([], |r| Ok(Cached {
            issuer_id: r.get(0)?,
            last_visit: r.get(1)?,
            visit_before: r.get(2)?,
            bytes: r.get::<_, i64>(3)? as u64 * FACT_BYTES + r.get::<_, i64>(4)? as u64 * FILING_BYTES + r.get::<_, i64>(5)? as u64 * PRICE_BYTES,
            mark: r.get::<_, Option<i64>>(6)?.map(|k| k != 0),
        })).map_err(store_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(store_error)
    }

    /// Drop an issuer whole: its facts, filings, listings and their prices,
    /// and its visits and mark.
    fn drop_issuer(store: &mut sqlite::Store, id: i32) -> Result<(), LocalError> {
        let tx = store.db.transaction().map_err(store_error)?;
        for sql in [
            "DELETE FROM fact WHERE issuer_id = ?1",
            "DELETE FROM filing WHERE issuer_id = ?1",
            "DELETE FROM price WHERE ticker IN (SELECT ticker FROM listing WHERE issuer_id = ?1)",
            "DELETE FROM depositary_ratio WHERE ticker IN (SELECT ticker FROM listing WHERE issuer_id = ?1)",
            "DELETE FROM listing WHERE issuer_id = ?1",
            "DELETE FROM issuer WHERE id = ?1",
            "DELETE FROM visit WHERE issuer_id = ?1",
            "DELETE FROM mark WHERE issuer_id = ?1",
            "DELETE FROM mark_cleared WHERE issuer_id = ?1",
        ] {
            tx.execute(sql, params![id]).map_err(store_error)?;
        }
        tx.commit().map_err(store_error)
    }
}

#[uniffi::export]
impl LocalStore {
    /// A visit to `ticker`'s company: its screen opened, now.
    pub fn visit(&self, ticker: String) -> Result<(), LocalError> {
        let mut store = self.store.lock().unwrap();
        let id = self.issuer_id(&mut store, &ticker)?;
        let now = chrono::Utc::now().timestamp();
        store.db.execute("INSERT INTO visit (issuer_id, at) VALUES (?1, ?2)", params![id, now]).map_err(store_error)?;
        Ok(())
    }

    /// `ticker`'s pin, under `budget` bytes on disk.
    pub fn pin(&self, ticker: String, budget: u64) -> Result<Pin, LocalError> {
        let mut store = self.store.lock().unwrap();
        let id = self.issuer_id(&mut store, &ticker)?;
        let cached = Self::cached(&store)?;
        let mark = cached.iter().find(|c| c.issuer_id == id).and_then(|c| c.mark);
        Ok(Pin { kept: decide(&cached, budget).kept.contains(&id), mark })
    }

    /// Mark `ticker`'s company: true to keep it whatever its rank, false to
    /// drop it first, None to leave it to the rank.
    pub fn set_mark(&self, ticker: String, mark: Option<bool>) -> Result<(), LocalError> {
        let mut store = self.store.lock().unwrap();
        let id = self.issuer_id(&mut store, &ticker)?;
        // When, so the devices agree on the last (habits.rs).
        let now = chrono::Utc::now().timestamp();
        match mark {
            Some(keep) => store.db.execute("INSERT INTO mark (issuer_id, keep, at) VALUES (?1, ?2, ?3)
                                            ON CONFLICT (issuer_id) DO UPDATE SET keep = excluded.keep, at = excluded.at", params![id, keep as i64, now])
                .and_then(|_| store.db.execute("DELETE FROM mark_cleared WHERE issuer_id = ?1", params![id])),
            None => store.db.execute("DELETE FROM mark WHERE issuer_id = ?1", params![id])
                .and_then(|_| store.db.execute("INSERT INTO mark_cleared (issuer_id, at) VALUES (?1, ?2)
                                                ON CONFLICT (issuer_id) DO UPDATE SET at = excluded.at", params![id, now])),
        }.map_err(store_error)?;
        Ok(())
    }

    /// Keep the store under `budget` bytes: drop what the rule says, lowest
    /// rank first. Returns the names of the companies dropped.
    pub fn evict(&self, budget: u64) -> Result<Vec<String>, LocalError> {
        let mut store = self.store.lock().unwrap();
        let decision = decide(&Self::cached(&store)?, budget);
        let mut dropped = Vec::new();
        for id in decision.drop {
            if let Some(issuer) = store.issuer(id).map_err(store_error)? { dropped.push(issuer.name) }
            Self::drop_issuer(&mut store, id)?;
        }
        Ok(dropped)
    }
}

/// The budget when the app sets none (exported, so the app and the store
/// agree).
#[uniffi::export]
pub fn default_cache_budget() -> u64 {
    DEFAULT_BUDGET
}

#[cfg(test)]
mod tests {
    use super::*;
    use equities::store::Store;

    #[test]
    fn visits_marks_and_eviction() {
        let dir = std::env::temp_dir().join(format!("cache-test-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        let local = LocalStore::open(dir.to_string_lossy().into()).unwrap();
        {
            let mut s = local.store.lock().unwrap();
            for (name, ticker) in [("Apple Inc.", "AAPL"), ("NVIDIA CORP", "NVDA")] {
                let issuer = s.add_issuer(name, None, None).unwrap();
                s.put_listing(&equities::store::ListingRow { ticker: ticker.into(), issuer_id: issuer.id, exchange: None, currency: "USD".into() }).unwrap();
                s.put_prices(&[equities::store::Price { ticker: ticker.into(), date: chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(), close: 1.0, adj_close: None, split_factor: 1.0, dividend: 0.0 }]).unwrap();
            }
        }
        local.visit("AAPL".into()).unwrap();
        local.visit("AAPL".into()).unwrap();
        local.visit("NVDA".into()).unwrap();
        assert_eq!(local.pin("AAPL".into(), DEFAULT_BUDGET).unwrap(), Pin { kept: true, mark: None });
        assert_eq!(local.pin("NVDA".into(), DEFAULT_BUDGET).unwrap(), Pin { kept: false, mark: None });
        local.set_mark("NVDA".into(), Some(false)).unwrap();
        // Over budget (zero), the one marked for deletion goes first, then
        // the rest.
        assert_eq!(local.evict(0).unwrap(), vec!["NVIDIA CORP".to_string(), "Apple Inc.".to_string()]);
        assert!(!local.has("NVDA".into()).unwrap());
        let _ = std::fs::remove_file(&dir);
    }
}
