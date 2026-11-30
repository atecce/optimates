//! A company's series from a local store, as the app will draw them:
//! equities::local over the store's reports. Prints each series' last
//! values, to compare with the API's.
//!
//!     cargo run --release -p equities-sqlite --example series -- DB TICKER ITEM[:PERIOD] ...

use equities::item::Source;
use equities::local::{latest, reported, series};
use equities::store::Store;
use equities::{Issuer, Ticker};
use sqlite::SqliteStore;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut store = SqliteStore::open(&args[0]).unwrap();
    let listing = store.listing(&args[1]).unwrap().expect("not in the store");
    let issuer = store.issuer(listing.issuer_id).unwrap().unwrap();
    let reports = store.reports(issuer.id, "edgar").unwrap();
    let items = latest(reported(Ticker::new(&args[1]), Issuer::Sec(issuer.cik.unwrap() as u64), Source::Edgar, reports));
    for want in &args[2..] {
        let (item, period) = want.split_once(':').unwrap_or((want, "12m"));
        for s in series(&items, &[item.to_string()], &[period.to_string()]) {
            let tail: Vec<String> = s.points.iter().rev().take(4).rev().map(|p| {
                let d = chrono::DateTime::from_timestamp(p.time as i64, 0).unwrap().date_naive();
                format!("{} {}", d, p.value)
            }).collect();
            println!("{} {} {}: {} points; {}", s.item, s.period, s.currency, s.points.len(), tail.join(", "));
        }
    }
}
