//! PgStore end to end, the same case as equities/sqlite's SqliteStore test,
//! in a scratch database built from equities::schema (created and dropped
//! here). Without a Postgres server to reach (CI), it says so and passes.

use equities::listing::{choose_sorted, Vintage};
use equities::store::{FactRow, FilingRow, ListingRow, PriceRow, Store};
use postgres::{Client, NoTls};
use store::pg_store::PgStore;

#[test]
fn store_round_trip() {
    let Ok(mut admin) = Client::connect("host=localhost dbname=postgres", NoTls) else {
        eprintln!("no Postgres on localhost: skipped");
        return;
    };
    let name = format!("equities_store_test_{}", std::process::id());
    admin.batch_execute(&format!("CREATE DATABASE {}", name)).unwrap();
    let result = std::panic::catch_unwind(|| {
        let mut s = PgStore::new(Client::connect(&format!("host=localhost dbname={}", name), NoTls).unwrap());
        assert_eq!(s.migrate().unwrap(), ["001_observed"]);
        assert!(s.migrate().unwrap().is_empty());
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
        assert_eq!(s.put_facts(&[fact("k25", "Revenue", 416.0)]).unwrap(), 0);
        let reports = s.reports(1, "edgar").unwrap();
        assert_eq!(reports.iter().map(|r| r.item.as_str()).collect::<Vec<_>>(), ["NetIncome", "Revenue", "Revenue"]);
        let first: Vec<f64> = choose_sorted(reports.clone(), Vintage::First).map(|r| r.value).collect();
        let latest: Vec<f64> = choose_sorted(reports, Vintage::Latest).map(|r| r.value).collect();
        assert_eq!((first, latest), (vec![112.0, 416.0], vec![112.0, 417.0]));
        let p = PriceRow { ticker: "AAPL".into(), date: d(2026, 11, 27), close: 278.0, adj_close: Some(278.0), split_factor: 1.0, dividend: 0.0 };
        assert_eq!(s.put_prices(&[p.clone()]).unwrap(), 1);
        assert_eq!(s.prices("AAPL").unwrap(), vec![p]);
    });
    admin.batch_execute(&format!("DROP DATABASE {} WITH (FORCE)", name)).unwrap();
    if let Err(e) = result { std::panic::resume_unwind(e) }
}
