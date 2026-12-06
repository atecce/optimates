//! The device's index of EDINET's day lists: EDINET lists documents by day,
//! not by company, so a Tokyo company's reports are found here, the days
//! read newest first, a batch at a time (a company's latest reports come
//! first; its history fills in as the index reaches back). Only reports are
//! kept (lib's Document::is_report), each by its securities code. Tables of
//! the device's own, beside the companies.

use std::sync::Arc;

use chrono::NaiveDate;
use equities::sources::edinet::sync::Edinet;
use equities::sources::edinet::{sec_code, Document};
use equities::sources::Http;
use rusqlite::params;

use crate::{store_error, LocalError, LocalStore};

/// How far back EDINET's API lists documents (about ten years).
const WINDOW_DAYS: i64 = 3650;

/// Days read again each time: late filings and changes land in the last
/// week (the server's client does the same).
const RECENT_DAYS: i64 = 7;

pub fn prepare(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS edinet_day (date text PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS edinet_report (doc_id text PRIMARY KEY, sec_code text, document text NOT NULL);
         CREATE INDEX IF NOT EXISTS edinet_report_sec_code_idx ON edinet_report (sec_code);")
}

/// The reports indexed for `ticker` ("7203.T"), oldest first.
pub fn reports(db: &rusqlite::Connection, ticker: &str) -> Result<Vec<Document>, LocalError> {
    let mut q = db.prepare("SELECT document FROM edinet_report WHERE sec_code = ?1").map_err(store_error)?;
    let docs = q.query_map([sec_code(ticker)], |r| r.get::<_, String>(0)).map_err(store_error)?
        .filter_map(|j| serde_json::from_str::<Document>(&j.ok()?).ok())
        .collect::<Vec<_>>();
    let mut docs = docs;
    docs.sort_by(|a, b| a.submitted.cmp(&b.submitted));
    Ok(docs)
}

#[uniffi::export]
impl LocalStore {
    /// Read up to `days` of EDINET's day lists not yet indexed, newest
    /// first (the last week always again), with the user's `key`. Returns
    /// how many were read. Blocks: call it off the main thread.
    pub fn index_edinet(&self, http: Arc<dyn Http>, key: String, days: u32) -> Result<u32, LocalError> {
        let today = chrono::Local::now().date_naive();
        let mut edinet = Edinet::new(http, &key);
        let mut read = 0;
        for back in 0..WINDOW_DAYS {
            if read >= days { break }
            let date = today - chrono::Duration::days(back);
            {
                let store = self.store.lock().unwrap();
                let seen: bool = store.db.query_row("SELECT count(*) > 0 FROM edinet_day WHERE date = ?1", [date.to_string()], |r| r.get(0))
                    .map_err(store_error)?;
                if seen && back >= RECENT_DAYS { continue }
            }
            // Fetched without the store's lock: other calls go on meanwhile.
            let docs = edinet.day_reports(date).map_err(|message| LocalError::Sync { message })?;
            let store = self.store.lock().unwrap();
            for d in &docs {
                let json = serde_json::to_string(d).map_err(store_error)?;
                store.db.execute("INSERT OR REPLACE INTO edinet_report (doc_id, sec_code, document) VALUES (?1, ?2, ?3)",
                                 params![d.doc_id, d.sec_code, json]).map_err(store_error)?;
            }
            store.db.execute("INSERT OR IGNORE INTO edinet_day (date) VALUES (?1)", [date.to_string()]).map_err(store_error)?;
            read += 1;
        }
        Ok(read)
    }

    /// The oldest day the EDINET index reaches back to, if any.
    pub fn edinet_indexed_from(&self) -> Result<Option<i32>, LocalError> {
        let store = self.store.lock().unwrap();
        let oldest: Option<String> = store.db.query_row("SELECT min(date) FROM edinet_day", [], |r| r.get(0)).map_err(store_error)?;
        let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
        Ok(oldest.and_then(|d| d.parse::<NaiveDate>().ok()).map(|d| (d - epoch).num_days() as i32))
    }
}
