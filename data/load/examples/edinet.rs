//! A company's EDINET reports as read, for checking the reader: each value
//! as date, period, item, value, report (read only; nothing is written).
//!
//!     cargo run -p load --example edinet -- 7203.T

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let ticker = std::env::args().nth(1).ok_or("usage: edinet TICKER")?;
    let cache = edinet::Cache::new(edinet::Cache::default_dir());
    let company = load::sources::edinet(&cache, equities::Ticker::new(&ticker))?;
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
