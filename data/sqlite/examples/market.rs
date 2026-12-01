//! A company's market values computed the way the devices compute them
//! (equities::local::market), from a SQLite store synced by the sync
//! example, with prices from the Tiingo cache (put into the store, as a
//! device's Tiingo sync would) and FRED's series fetched. Prints date,
//! close, market cap, price-to-book, model price-to-book, a line a day, for
//! comparing with the server's.
//!
//!     cargo run --release -p sqlite --example market -- DB TICKER

use std::sync::Arc;

use equities::item::Source;
use equities::local::{market, market_series_ids, reported};
use equities::sources::{Header, Http, HttpError, HttpReply};
use equities::store::{PriceRow, Store as _};
use equities::{Issuer, Ticker};

struct Ureq;

impl Http for Ureq {
    fn get(&self, url: String, headers: Vec<Header>) -> Result<HttpReply, HttpError> {
        let mut req = ureq::get(&url);
        for h in headers { req = req.set(&h.name, &h.value) }
        match req.call() {
            Ok(r) => {
                let status = r.status();
                let mut body = Vec::new();
                std::io::Read::read_to_end(&mut r.into_reader(), &mut body).map_err(|e| HttpError::Transport { message: e.to_string() })?;
                Ok(HttpReply { status, body })
            }
            Err(ureq::Error::Status(status, _)) => Ok(HttpReply { status, body: vec![] }),
            Err(e) => Err(HttpError::Transport { message: e.to_string() }),
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (db, ticker) = (&args[0], args[1].to_uppercase());
    let mut store = sqlite::Store::open(db)?;
    let listing = store.listing(&ticker)?.ok_or("not synced: run the sync example first")?;
    let issuer_row = store.issuer(listing.issuer_id)?.ok_or("no issuer")?;
    let issuer = Issuer::Sec(issuer_row.cik.ok_or("no CIK")? as u64);
    if store.prices(&ticker)?.is_empty() {
        let cached = tiingo::Cache::new(tiingo::Cache::default_dir()).prices(&ticker)?;
        let rows: Vec<PriceRow> = cached.iter().filter_map(|p| Some(PriceRow {
            ticker: ticker.clone(), date: p.day()?, close: p.close, adj_close: Some(p.adj_close), split_factor: p.split_factor, dividend: p.dividend,
        })).collect();
        store.put_prices(&rows)?;
    }
    let prices = store.prices(&ticker)?;
    let ids = market_series_ids(issuer).into_iter().map(String::from).collect();
    let fred: Vec<(String, stats::Series)> = equities::sources::fred::fred_series(Arc::new(Ureq), ids).into_iter()
        .filter(|s| s.error.is_none())
        .map(|s| (s.id, stats::Series::new(s.points.iter().filter_map(|p| Some((chrono::DateTime::from_timestamp(p.time as i64, 0)?.date_naive(), p.value))))))
        .collect();
    let t = Ticker::new(&ticker);
    let items = reported(t, issuer, Source::Edgar, store.reports(issuer_row.id, "edgar")?);
    let f = |v: Option<f64>| v.map(|v| format!("{:.6}", v)).unwrap_or_default();
    for m in market(t, issuer, &prices, &items, &fred) {
        let day = chrono::DateTime::from_timestamp(m.time as i64, 0).unwrap().date_naive();
        println!("{}\t{}\t{:.4}\t{:.0}\t{}\t{}", day, m.currency, m.close, m.market_cap, f(m.price_to_book), f(m.fair_price_to_book));
    }
    Ok(())
}
