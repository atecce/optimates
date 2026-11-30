//! Sync one issuer from EDGAR into a SQLite file, the way the devices will:
//! equities::sources::edgar::sync through an Http (here ureq) into
//! SqliteStore. Progress on stdout, a line per filing.
//!
//!     EDGAR_CONTACT="Name email" cargo run --release -p equities-sqlite --example sync -- DB TICKER

use std::sync::Arc;

use equities::sources::edgar::sync::sync_issuer;
use equities::sources::{Header, Http, HttpError, HttpReply};
use sqlite::SqliteStore;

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let contact = std::env::var("EDGAR_CONTACT").expect("EDGAR_CONTACT: whom the SEC should contact");
    let mut store = SqliteStore::open(&args[0]).unwrap();
    let t = std::time::Instant::now();
    let synced = sync_issuer(Arc::new(Ureq), &mut store, &contact, &args[1], &mut |line| println!("{}", line));
    println!("{:?} in {:.0?}", synced, t.elapsed());
}
