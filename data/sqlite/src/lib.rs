//! equities::store::Store on SQLite, the devices': sqlite::Store, a
//! database file with equities::schema's tables, migrated on open, running
//! the same SQL texts (equities::store::sql) as pg::Store on the server.

use equities::listing::Report;
use equities::store::{numbered_for_sqlite, sql, FactRow, FilingRow, IssuerRow, ListingRow, Price};
use rusqlite::{params, Connection, OptionalExtension, Row};

pub use rusqlite;

/// Open (or create) the database at `path` (":memory:" for one in memory),
/// with foreign keys enforced, and apply the migrations it hasn't had.
pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let mut db = Connection::open(path)?;
    db.pragma_update(None, "foreign_keys", "ON")?;
    if path != ":memory:" { db.pragma_update(None, "journal_mode", "WAL")?; }
    migrate(&mut db)?;
    Ok(db)
}

/// Apply equities::schema's migrations not yet recorded, each in its own
/// transaction; returns the names applied.
pub fn migrate(db: &mut Connection) -> rusqlite::Result<Vec<&'static str>> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (name text PRIMARY KEY, applied_at text NOT NULL)")?;
    let mut applied = Vec::new();
    for (name, sql) in equities::schema::MIGRATIONS {
        let done: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE name = ?1)", [name], |r| r.get(0))?;
        if done { continue }
        let tx = db.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute("INSERT INTO schema_migrations (name, applied_at) VALUES (?1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))", [name])?;
        tx.commit()?;
        applied.push(*name);
    }
    Ok(applied)
}

/// equities::store::Store on a SQLite database.
pub struct Store {
    pub db: Connection,
}

impl Store {
    /// Open (or create) the store at `path`; see [`open`].
    pub fn open(path: &str) -> rusqlite::Result<Store> {
        Ok(Store { db: open(path)? })
    }
}

fn q(text: &str) -> String {
    numbered_for_sqlite(text)
}

fn issuer(r: &Row) -> rusqlite::Result<IssuerRow> {
    Ok(IssuerRow { id: r.get(0)?, name: r.get(1)?, cik: r.get(2)?, edinet_code: r.get(3)?, mops_code: r.get(4)?, sic: r.get(5)? })
}

impl equities::store::Store for Store {
    type Error = rusqlite::Error;

    fn issuer_by_cik(&mut self, cik: i64) -> rusqlite::Result<Option<IssuerRow>> {
        self.db.query_row(&q(sql::ISSUER_BY_CIK), [cik], issuer).optional()
    }

    fn issuer_by_mops_code(&mut self, code: &str) -> rusqlite::Result<Option<IssuerRow>> {
        self.db.query_row(&q(sql::ISSUER_BY_MOPS_CODE), [code], issuer).optional()
    }

    fn issuer(&mut self, id: i32) -> rusqlite::Result<Option<IssuerRow>> {
        self.db.query_row(&q(sql::ISSUER), [id], issuer).optional()
    }

    fn accessions(&mut self, issuer_id: i32) -> rusqlite::Result<Vec<String>> {
        let mut s = self.db.prepare(&q(sql::ACCESSIONS))?;
        let rows = s.query_map([issuer_id], |r| r.get(0))?;
        rows.collect()
    }

    fn add_issuer(&mut self, name: &str, cik: Option<i64>, sic: Option<&str>) -> rusqlite::Result<IssuerRow> {
        self.db.query_row(&q(sql::ADD_ISSUER), params![name, cik, sic], issuer)
    }

    fn add_mops_issuer(&mut self, name: &str, code: &str) -> rusqlite::Result<IssuerRow> {
        self.db.query_row(&q(sql::ADD_MOPS_ISSUER), params![name, code], issuer)
    }

    fn issuer_by_edinet_code(&mut self, code: &str) -> rusqlite::Result<Option<IssuerRow>> {
        self.db.query_row(&q(sql::ISSUER_BY_EDINET_CODE), [code], issuer).optional()
    }

    fn add_edinet_issuer(&mut self, name: &str, code: &str) -> rusqlite::Result<IssuerRow> {
        self.db.query_row(&q(sql::ADD_EDINET_ISSUER), params![name, code], issuer)
    }

    fn put_listing(&mut self, l: &ListingRow) -> rusqlite::Result<()> {
        self.db.execute(&q(sql::PUT_LISTING), params![l.ticker, l.issuer_id, l.exchange, l.currency]).map(|_| ())
    }

    fn listing(&mut self, ticker: &str) -> rusqlite::Result<Option<ListingRow>> {
        self.db.query_row(&q(sql::LISTING), [ticker], |r| Ok(ListingRow {
            ticker: r.get(0)?, issuer_id: r.get(1)?, exchange: r.get(2)?, currency: r.get(3)?,
        })).optional()
    }

    fn put_filing(&mut self, f: &FilingRow) -> rusqlite::Result<()> {
        self.db.execute(&q(sql::PUT_FILING), params![f.accession, f.issuer_id, f.source, f.form, f.period_end, f.filed_at]).map(|_| ())
    }

    fn put_facts(&mut self, facts: &[FactRow]) -> rusqlite::Result<usize> {
        let tx = self.db.transaction()?;
        let mut new = 0;
        {
            let mut put = tx.prepare(&q(sql::PUT_FACT))?;
            for f in facts {
                new += put.execute(params![f.issuer_id, f.item, f.period, f.period_end, f.currency, f.value, f.accession])?;
            }
        }
        tx.commit()?;
        Ok(new)
    }

    fn reports(&mut self, issuer_id: i32, source: &str) -> rusqlite::Result<Vec<Report>> {
        let mut s = self.db.prepare(&q(sql::REPORTS))?;
        let rows = s.query_map(params![issuer_id, source], |r| Ok(Report {
            item: r.get(0)?, period: r.get(1)?, period_end: r.get(2)?, currency: r.get(3)?,
            value: r.get(4)?, filed_at: r.get(5)?, accession: r.get(6)?,
        }))?;
        rows.collect()
    }

    fn put_prices(&mut self, prices: &[Price]) -> rusqlite::Result<usize> {
        let tx = self.db.transaction()?;
        let mut n = 0;
        {
            let mut put = tx.prepare(&q(sql::PUT_PRICE))?;
            for p in prices {
                n += put.execute(params![p.ticker, p.date, p.close, p.adj_close, p.split_factor, p.dividend])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    fn prices(&mut self, ticker: &str) -> rusqlite::Result<Vec<Price>> {
        let mut s = self.db.prepare(&q(sql::PRICES))?;
        let rows = s.query_map([ticker], |r| Ok(Price {
            ticker: r.get(0)?, date: r.get(1)?, close: r.get(2)?, adj_close: r.get(3)?, split_factor: r.get(4)?, dividend: r.get(5)?,
        }))?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once_and_keeps_dates_and_keys() {
        let mut db = open(":memory:").unwrap();
        assert!(migrate(&mut db).unwrap().is_empty());   // already applied on open
        let tables: i64 = db.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name <> 'schema_migrations'", [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 19);
        db.execute("INSERT INTO issuer (id, name, cik) VALUES (1, 'Apple Inc.', 320193)", []).unwrap();
        let end = chrono::NaiveDate::from_ymd_opt(2025, 9, 27).unwrap();
        db.execute("INSERT INTO filing VALUES ('0000320193-25-000079', 1, 'edgar', '10-K', ?1, ?1)", [end]).unwrap();
        db.execute("INSERT INTO fact VALUES (1, 'Revenue', '12m', ?1, 'USD', 416.161e9, '0000320193-25-000079')", [end]).unwrap();
        let back: chrono::NaiveDate = db.query_row("SELECT period_end FROM fact", [], |r| r.get(0)).unwrap();
        assert_eq!(back, end);
        // A fact for a filing the store doesn't have is refused.
        assert!(db.execute("INSERT INTO fact VALUES (1, 'Revenue', '3m', ?1, 'USD', 1.0, 'nope')", [end]).is_err());
    }

    /// The Store, end to end: an issuer, its listing, a filing and its
    /// restatement, the reports back sorted, and the choice made from them.
    #[test]
    fn store_round_trip() {
        use equities::listing::{choose_sorted, Vintage};
        use equities::store::Store as _;
        let mut s = Store::open(":memory:").unwrap();
        assert_eq!(s.issuer_by_cik(320193).unwrap(), None);
        let apple = s.add_issuer("Apple Inc.", Some(320193), Some("3571")).unwrap();
        let other = s.add_issuer("Other", Some(1), None).unwrap();
        assert_eq!((apple.id, other.id), (1, 2));
        assert_eq!(s.issuer_by_cik(320193).unwrap(), Some(apple.clone()));
        s.put_listing(&ListingRow { ticker: "AAPL".into(), issuer_id: apple.id, exchange: Some("NASDAQ".into()), currency: "USD".into() }).unwrap();
        assert_eq!(s.listing("AAPL").unwrap().unwrap().issuer_id, 1);
        let d = |y, m, dd| chrono::NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        for (acc, filed) in [("k25", d(2025, 10, 31)), ("k26", d(2026, 10, 30))] {
            s.put_filing(&FilingRow { accession: acc.into(), issuer_id: 1, source: "edgar".into(), form: "10-K".into(), period_end: None, filed_at: filed }).unwrap();
        }
        let fact = |acc: &str, item: &str, v| FactRow {
            issuer_id: 1, item: item.into(), period: "12m".into(), period_end: d(2025, 9, 27), currency: "USD".into(), value: v, accession: acc.into(),
        };
        assert_eq!(s.put_facts(&[fact("k25", "Revenue", 416.0), fact("k25", "NetIncome", 112.0), fact("k26", "Revenue", 417.0)]).unwrap(), 3);
        assert_eq!(s.put_facts(&[fact("k25", "Revenue", 416.0)]).unwrap(), 0);   // already there
        let reports = s.reports(1, "edgar").unwrap();
        assert_eq!(reports.iter().map(|r| r.item.as_str()).collect::<Vec<_>>(), ["NetIncome", "Revenue", "Revenue"]);
        let first: Vec<f64> = choose_sorted(reports.clone(), Vintage::First).map(|r| r.value).collect();
        let latest: Vec<f64> = choose_sorted(reports, Vintage::Latest).map(|r| r.value).collect();
        assert_eq!((first, latest), (vec![112.0, 416.0], vec![112.0, 417.0]));
        let p = Price { ticker: "AAPL".into(), date: d(2026, 11, 27), close: 278.0, adj_close: Some(278.0), split_factor: 1.0, dividend: 0.0 };
        assert_eq!(s.put_prices(&[p.clone()]).unwrap(), 1);
        assert_eq!(s.prices("AAPL").unwrap(), vec![p]);
    }
}
