//! A company's filings from one source as read, for checking the readers:
//! each value as date, period, item, value, filing (read only; nothing is
//! written). The caches are the usual ones, or EDGAR_CACHE, EDINET_CACHE and
//! MOPS_CACHE.
//!
//!     cargo run -p load --example read -- edgar AAPL
//!     cargo run -p load --example read -- edinet 7203.T
//!     cargo run -p load --example read -- mops 2330.TW

use std::error::Error;

use equities::item::Source;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(source), Some(ticker)) = (args.next(), args.next()) else {
        return Err("usage: read edgar|edinet|mops TICKER".into());
    };
    let ticker = equities::Ticker::new(&ticker);
    let company = match source.parse::<Source>()? {
        Source::Edgar => load::sources::edgar(&edgar::Cache::new(edgar::Cache::default_dir()), ticker)?,
        Source::Edinet => load::sources::edinet(&edinet::Cache::new(edinet::Cache::default_dir()), ticker)?,
        Source::Mops => load::sources::mops(&mops::Cache::new(mops::Cache::default_dir()), ticker)?,
    };
    for mut filing in company.filings {
        let accession = filing.filed().accession.clone();
        let read = filing.read();
        for note in &read.notes { eprintln!("{}: {}", accession, note) }
        for it in read.items {
            println!("{}\t{}\t{}\t{}\t{}", it.date, it.p, it.item, it.val, accession);
        }
    }
    Ok(())
}
