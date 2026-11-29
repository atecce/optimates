//! Funds' portfolios into Postgres: every N-PORT report since late 2019 for
//! each fund, and every holding on it (fund_report, fund_holding), from the
//! data sets in the EDGAR cache (`edgar-funds` fetches them).
//!
//!     store-funds IVV VOO MINT
//!     store-funds --list funds/all.txt
//!     store-funds --isins                  # only the ISIN map (figi-fetch's cache)
//!
//! A ticker names a share class; its series is the fund, so two classes of
//! one fund write one portfolio. All the funds are read in one pass over
//! the quarters (each quarter's holdings table is a gigabyte). SPY is a
//! unit investment trust and files no N-PORT: IVV and VOO hold the same
//! S&P 500.

use std::error::Error;

use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut tickers: Vec<String> = Vec::new();
    let mut isins_only = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--list" {
            let path = args.next().ok_or("--list needs a file")?;
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path, e))?;
            tickers.extend(text.lines().map(|l| l.split('#').next().unwrap_or("").trim().to_string()).filter(|l| !l.is_empty()));
        } else if a == "--isins" {
            isins_only = true;
        } else {
            tickers.push(a);
        }
    }
    if tickers.is_empty() && !isins_only {
        return Err("usage: store-funds TICKER ... | --list FILE | --isins".into());
    }

    // The schema first, with the store's migrations.
    let mut store = store::Store::connect(&store::default_url())?;
    for m in store.migrate()? {
        eprintln!("applied {}", m);
    }
    drop(store);
    let mut db = Client::connect(&store::default_url(), NoTls)?;
    if !tickers.is_empty() {
        write_portfolios(&mut db, &tickers)?;
    }
    write_isins(&mut db)?;
    Ok(())
}

/// Every N-PORT report of each fund, and its holdings.
fn write_portfolios(db: &mut Client, tickers: &[String]) -> Result<(), Box<dyn Error>> {
    let cache = edgar::Cache::new(edgar::Cache::default_dir());
    let mut classes = Vec::new();
    for t in tickers {
        match cache.fund_class(t) {
            Ok(c) => classes.push(c),
            Err(e) => eprintln!("{}: {}", t, e),
        }
    }
    let mut series: Vec<&str> = classes.iter().map(|c| c.series_id.as_str()).collect();
    series.sort();
    series.dedup();
    eprintln!("reading {} funds' N-PORT reports", series.len());
    let portfolios = cache.portfolios_of(&series)?;
    for c in &classes {
        db.execute("INSERT INTO fund_class (ticker, cik, series_id, class_id) VALUES ($1, $2, $3, $4)
                    ON CONFLICT (ticker) DO UPDATE SET cik = EXCLUDED.cik, series_id = EXCLUDED.series_id, class_id = EXCLUDED.class_id",
            &[&c.ticker, &(c.cik as i64), &c.series_id, &c.class_id])?;
    }
    let (mut reports, mut holdings) = (0, 0);
    for (series_id, list) in &portfolios {
        for p in list {
            let mut tx = db.transaction()?;
            // A later filing for the same date replaces the earlier.
            tx.execute("DELETE FROM fund_report WHERE series_id = $1 AND report_date = $2", &[series_id, &p.report_date])?;
            tx.execute("INSERT INTO fund_report (accession, series_id, report_date, net_assets) VALUES ($1, $2, $3, $4)",
                &[&p.accession, series_id, &p.report_date, &p.net_assets])?;
            let insert = tx.prepare(
                "INSERT INTO fund_holding (accession, position, issuer, title, cusip, isin, ticker, value_usd, percent,
                     asset_category, issuer_type, country, maturity, coupon_type, coupon)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)")?;
            for (i, h) in p.holdings.iter().enumerate() {
                tx.execute(&insert, &[&p.accession, &(i as i32), &h.issuer, &blank(&h.title), &blank(&h.cusip),
                    &h.isin, &h.ticker, &h.value_usd, &h.percent, &blank(&h.asset_category), &blank(&h.issuer_type),
                    &blank(&h.country), &h.maturity, &h.coupon_type, &h.coupon])?;
                holdings += 1;
            }
            tx.commit()?;
            reports += 1;
        }
        eprintln!("{}: {} reports", series_id, list.len());
    }
    println!("{} funds, {} reports, {} holdings written", portfolios.len(), reports, holdings);
    Ok(())
}

/// What the holdings' ISINs trade as (figi-fetch's cache), for the API's
/// join from a fund's stocks to listings.
fn write_isins(db: &mut Client) -> Result<(), Box<dyn Error>> {
    let isins = figi::read()?;
    let mut tx = db.transaction()?;
    let upsert = tx.prepare("INSERT INTO security_isin (isin, ticker, name, security_type) VALUES ($1, $2, $3, $4)
                             ON CONFLICT (isin) DO UPDATE SET ticker = EXCLUDED.ticker, name = EXCLUDED.name,
                                 security_type = EXCLUDED.security_type")?;
    let mut mapped = 0;
    for (isin, listing) in &isins {
        let Some(l) = listing else { continue };
        tx.execute(&upsert, &[isin, &l.ticker, &l.name, &l.security_type])?;
        mapped += 1;
    }
    tx.commit()?;
    println!("{} ISINs mapped to tickers", mapped);
    Ok(())
}

/// N-PORT's blanks: empty, "N/A", or a CUSIP of zeros.
fn blank(s: &str) -> Option<&str> {
    Some(s).filter(|s| !s.is_empty() && *s != "N/A" && *s != "000000000")
}
