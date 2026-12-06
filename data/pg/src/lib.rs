//! equities::store::Store on Postgres, the server's: pg::Store runs the same
//! SQL texts (equities::store::sql) as sqlite::Store does on the devices.

use equities::listing::Report;
use equities::store::{sql, FactRow, FilingRow, IssuerRow, ListingRow, Price};
use postgres::{Client, Row};

/// The store on a Postgres connection.
pub struct Store {
    pub db: Client,
}

impl Store {
    pub fn new(db: Client) -> Store {
        Store { db }
    }

    /// A database with equities::schema's tables: the migrations applied
    /// in order and recorded, as sqlite::Store applies them.
    pub fn migrate(&mut self) -> Result<Vec<&'static str>, postgres::Error> {
        self.db.batch_execute("CREATE TABLE IF NOT EXISTS schema_migrations (name text PRIMARY KEY, applied_at text NOT NULL)")?;
        let mut applied = Vec::new();
        for (name, text) in equities::schema::MIGRATIONS {
            if self.db.query_opt("SELECT 1 FROM schema_migrations WHERE name = $1", &[name])?.is_some() { continue }
            let mut tx = self.db.transaction()?;
            tx.batch_execute(text)?;
            tx.execute("INSERT INTO schema_migrations (name, applied_at) VALUES ($1, to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))", &[name])?;
            tx.commit()?;
            applied.push(*name);
        }
        Ok(applied)
    }
}

fn issuer(r: &Row) -> IssuerRow {
    IssuerRow { id: r.get(0), name: r.get(1), cik: r.get(2), edinet_code: r.get(3), mops_code: r.get(4), sic: r.get(5) }
}

impl equities::store::Store for Store {
    type Error = postgres::Error;

    fn issuer_by_cik(&mut self, cik: i64) -> Result<Option<IssuerRow>, postgres::Error> {
        Ok(self.db.query_opt(sql::ISSUER_BY_CIK, &[&cik])?.as_ref().map(issuer))
    }

    fn issuer_by_mops_code(&mut self, code: &str) -> Result<Option<IssuerRow>, postgres::Error> {
        Ok(self.db.query_opt(sql::ISSUER_BY_MOPS_CODE, &[&code])?.as_ref().map(issuer))
    }

    fn issuer(&mut self, id: i32) -> Result<Option<IssuerRow>, postgres::Error> {
        Ok(self.db.query_opt(sql::ISSUER, &[&id])?.as_ref().map(issuer))
    }

    fn accessions(&mut self, issuer_id: i32) -> Result<Vec<String>, postgres::Error> {
        Ok(self.db.query(sql::ACCESSIONS, &[&issuer_id])?.iter().map(|r| r.get(0)).collect())
    }

    fn add_issuer(&mut self, name: &str, cik: Option<i64>, sic: Option<&str>) -> Result<IssuerRow, postgres::Error> {
        Ok(issuer(&self.db.query_one(sql::ADD_ISSUER, &[&name, &cik, &sic])?))
    }

    fn add_mops_issuer(&mut self, name: &str, code: &str) -> Result<IssuerRow, postgres::Error> {
        Ok(issuer(&self.db.query_one(sql::ADD_MOPS_ISSUER, &[&name, &code])?))
    }

    fn issuer_by_edinet_code(&mut self, code: &str) -> Result<Option<IssuerRow>, postgres::Error> {
        Ok(self.db.query_opt(sql::ISSUER_BY_EDINET_CODE, &[&code])?.as_ref().map(issuer))
    }

    fn add_edinet_issuer(&mut self, name: &str, code: &str) -> Result<IssuerRow, postgres::Error> {
        Ok(issuer(&self.db.query_one(sql::ADD_EDINET_ISSUER, &[&name, &code])?))
    }

    fn put_listing(&mut self, l: &ListingRow) -> Result<(), postgres::Error> {
        self.db.execute(sql::PUT_LISTING, &[&l.ticker, &l.issuer_id, &l.exchange, &l.currency]).map(|_| ())
    }

    fn listing(&mut self, ticker: &str) -> Result<Option<ListingRow>, postgres::Error> {
        Ok(self.db.query_opt(sql::LISTING, &[&ticker])?.map(|r| ListingRow {
            ticker: r.get(0), issuer_id: r.get(1), exchange: r.get(2), currency: r.get(3),
        }))
    }

    fn put_filing(&mut self, f: &FilingRow) -> Result<(), postgres::Error> {
        self.db.execute(sql::PUT_FILING, &[&f.accession, &f.issuer_id, &f.source, &f.form, &f.period_end, &f.filed_at]).map(|_| ())
    }

    fn put_facts(&mut self, facts: &[FactRow]) -> Result<usize, postgres::Error> {
        let mut tx = self.db.transaction()?;
        let put = tx.prepare(sql::PUT_FACT)?;
        let mut new = 0;
        for f in facts {
            new += tx.execute(&put, &[&f.issuer_id, &f.item, &f.period, &f.period_end, &f.currency, &f.value, &f.accession])? as usize;
        }
        tx.commit()?;
        Ok(new)
    }

    fn reports(&mut self, issuer_id: i32, source: &str) -> Result<Vec<Report>, postgres::Error> {
        Ok(self.db.query(sql::REPORTS, &[&issuer_id, &source])?.iter().map(|r| Report {
            item: r.get(0), period: r.get(1), period_end: r.get(2), currency: r.get(3),
            value: r.get(4), filed_at: r.get(5), accession: r.get(6),
        }).collect())
    }

    fn put_prices(&mut self, prices: &[Price]) -> Result<usize, postgres::Error> {
        let mut tx = self.db.transaction()?;
        let put = tx.prepare(sql::PUT_PRICE)?;
        let mut n = 0;
        for p in prices {
            n += tx.execute(&put, &[&p.ticker, &p.date, &p.close, &p.adj_close, &p.split_factor, &p.dividend])? as usize;
        }
        tx.commit()?;
        Ok(n)
    }

    fn prices(&mut self, ticker: &str) -> Result<Vec<Price>, postgres::Error> {
        Ok(self.db.query(sql::PRICES, &[&ticker])?.iter().map(|r| Price {
            ticker: r.get(0), date: r.get(1), close: r.get(2), adj_close: r.get(3), split_factor: r.get(4), dividend: r.get(5),
        }).collect())
    }
}
