//! Sync one issuer from EDGAR (or a Taipei listing from MOPS) into a SQLite
//! file, the way the devices do:
//! equities::sources::edgar::sync through an Http (here ureq) into
//! sqlite::Store. Progress on stdout, a line per filing.
//!
//!     EDGAR_CONTACT="Name email" cargo run --release -p sqlite --example sync -- DB TICKER

use std::sync::Arc;

use equities::sources::edgar::sync::sync_issuer;
use equities::sources::{Header, Http, HttpError, HttpReply};

struct Ureq;

#[async_trait::async_trait]
impl Http for Ureq {
    async fn get(&self, url: String, headers: Vec<Header>) -> Result<HttpReply, HttpError> {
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
    let mut store = sqlite::Store::open(&args[0]).unwrap();
    let t = std::time::Instant::now();
    // A Taipei listing from MOPS, the rest from EDGAR, as the devices do.
    let synced = if args[1].to_uppercase().ends_with(".TW") {
        let today = chrono::Local::now().date_naive();
        equities::sources::mops::sync::sync_listing(Arc::new(Ureq), &mut store, &args[1].to_uppercase(), today, &mut |line| println!("{}", line))
    } else {
        sync_issuer(Arc::new(Ureq), &mut store, &contact, &args[1], &mut |line| println!("{}", line))
    };
    println!("{:?} in {:.0?}", synced, t.elapsed());
}
