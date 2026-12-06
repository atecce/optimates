//! A kept company valued by the published models, through LocalStore as
//! the devices do: DB (a store with the company and its prices), the
//! published models.json, a ticker.
//!
//!     cargo run --release -p equities-apple --example models -- DB MODELS TICKER

use std::sync::Arc;

use equities::sources::{Header, Http, HttpError, HttpReply};
use equities_apple::LocalStore;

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
    let store = LocalStore::open(args[0].clone()).unwrap();
    let published = std::fs::read_to_string(&args[1]).unwrap();
    for v in store.model_values_now(Arc::new(Ureq), published, args[2].clone()).unwrap() {
        println!("{:<12} {:>12} market {:.3e} on {} (fit of {}): {}", v.name,
                 v.value.map(|x| format!("{:.3e}", x)).unwrap_or("-".into()), v.market_value, v.date, v.fitted_on,
                 v.value.map(|x| format!("x{:.2}", v.market_value / x)).unwrap_or_default());
    }
}
