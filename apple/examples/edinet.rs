//! Index EDINET's recent day lists and sync a Tokyo listing into a SQLite
//! file through LocalStore, as the devices do, with the key from
//! EDINET_API_KEY (never printed). Prints the counts and each report read.
//!
//!     EDINET_API_KEY=… cargo run --release -p equities-apple --example edinet -- DB TICKER DAYS

use std::sync::Arc;

use equities::sources::{Header, Http, HttpError, HttpReply};
use equities_apple::{LocalStore, SyncProgress};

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
                std::io::Read::read_to_end(&mut r.into_reader(), &mut body).map_err(|_| HttpError::Transport { message: "reading the reply".into() })?;
                Ok(HttpReply { status, body })
            }
            Err(ureq::Error::Status(status, r)) => {
                let mut body = Vec::new();
                let _ = std::io::Read::read_to_end(&mut r.into_reader(), &mut body);
                Ok(HttpReply { status, body })
            }
            // ureq's errors quote the URL, which holds the key: not passed on.
            Err(_) => Err(HttpError::Transport { message: "no reply".into() }),
        }
    }
}

struct Print;

impl SyncProgress for Print {
    fn line(&self, text: String) { println!("{}", text) }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let key = std::env::var("EDINET_API_KEY").expect("EDINET_API_KEY");
    let store = LocalStore::open(args[0].clone()).unwrap();
    let days: u32 = args[2].parse().unwrap();
    let t = std::time::Instant::now();
    let read = store.index_edinet_now(Arc::new(Ureq), key.clone(), days);
    println!("indexed {:?} days in {:.0?}", read.map_err(|e| e.to_string()), t.elapsed());
    let synced = store.sync_now(Arc::new(Ureq), String::new(), Some(key), args[1].clone(), Arc::new(Print));
    println!("{:?} in {:.0?}", synced.map_err(|e| e.to_string()), t.elapsed());
}
