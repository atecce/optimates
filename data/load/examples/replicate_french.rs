//! Fama and French's factors rebuilt on our own cross-section, against
//! theirs: each month-end since 2011, every listing's characteristics from
//! what it had filed by then (lib's equities::characteristics) and its
//! total return over the next month (Stooq's month-end closes, adjusted for
//! splits and dividends); HML, RMW and CMA from 2×3 sorts on size and
//! book-to-market, profitability and investment (lib's
//! backtest::factors::two_by_three), and SMB averaged over the three; then
//! each against French's published series (data/french's cache): their
//! correlation, and the average month of each.
//!
//!     cargo run --release -p load --example replicate_french
//!
//! Ours is the S&P 500 and the rest of our listings, large companies all,
//! breakpoints from themselves; French's is every NYSE, AMEX and NASDAQ
//! stock, breakpoints from NYSE's, rebalanced each June. Expect HML, RMW and
//! CMA to move with his and SMB not to: our "small" is his big.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use backtest::factors::{two_by_three, Member};
use chrono::{Datelike, NaiveDate};
use equities::characteristics::{characteristics, Characteristics};
use equities::listing::Report;
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut reports: HashMap<String, Vec<Report>> = HashMap::new();
    for r in db.query(
        "SELECT l.ticker, f.item, f.period, f.period_end, f.currency::text, f.value, g.filed_at, g.accession
         FROM listing l JOIN fact f USING (issuer_id) JOIN filing g USING (accession)
         WHERE NOT f.derived AND f.item IN ('StockholdersEquity', 'TotalAssets', 'OperatingIncome')
           AND f.currency = 'USD' AND g.source = 'edgar'", &[])? {
        reports.entry(r.get(0)).or_default().push(Report {
            item: r.get(1), period: r.get(2), period_end: r.get(3), currency: r.get::<_, String>(4).trim().to_string(),
            value: r.get(5), filed_at: r.get(6), accession: r.get(7),
        });
    }
    // Market value on each month's last market day, in dollars.
    let mut caps: BTreeMap<(i32, u32), Vec<(NaiveDate, String, f64)>> = BTreeMap::new();
    for r in db.query(
        "SELECT DISTINCT ON (ticker, date_trunc('month', date)) date, ticker, market_cap FROM market
         WHERE date >= '2011-01-01' AND market_cap > 0 AND currency = 'USD'
         ORDER BY ticker, date_trunc('month', date), date DESC", &[])? {
        let d: NaiveDate = r.get(0);
        caps.entry((d.year(), d.month())).or_default().push((d, r.get(1), r.get(2)));
    }
    // Month-end total-return closes, by ticker and month.
    let mut close: HashMap<(String, i32, u32), f64> = HashMap::new();
    for r in db.query("SELECT symbol, date, close FROM stooq_month WHERE date >= '2011-01-01' AND close > 0", &[])? {
        let d: NaiveDate = r.get(1);
        close.insert((r.get(0), d.year(), d.month()), r.get(2));
    }
    let french = french::factors()?;

    // Each month: our three spreads and SMB, for the month after.
    let pick: [fn(&Characteristics) -> Option<f64>; 3] = [|c| c.book_to_market, |c| c.profitability, |c| c.investment];
    let mut ours: BTreeMap<NaiveDate, [f64; 4]> = BTreeMap::new();
    for (&(y, m), rows) in &caps {
        let date = rows.iter().map(|r| r.0).max().unwrap();
        let next = NaiveDate::from_ymd_opt(y, m, 1).unwrap().checked_add_months(chrono::Months::new(1)).unwrap();
        let mut members: [Vec<Member>; 3] = Default::default();
        for (_, ticker, cap) in rows {
            let (Some(rs), Some(a), Some(b)) = (reports.get(ticker), close.get(&(ticker.clone(), y, m)),
                                                close.get(&(ticker.clone(), next.year(), next.month()))) else { continue };
            let c = characteristics(rs, Some(*cap), date);
            for (k, f) in pick.iter().enumerate() {
                if let Some(v) = f(&c) { members[k].push(Member { size: *cap, characteristic: v, next_return: b / a - 1.0 }) }
            }
        }
        let sorts: Vec<_> = members.iter().enumerate().map(|(k, ms)| two_by_three(ms, k == 2)).collect();
        if let (Some(h), Some(r), Some(c)) = (sorts[0], sorts[1], sorts[2]) {
            let smb = (h.small_minus_big + r.small_minus_big + c.small_minus_big) / 3.0;
            ours.insert(next, [smb, h.spread, r.spread, c.spread]);
        }
    }

    // Against French's, month by month.
    let theirs = |f: &equities::sources::french::Factors| [f.smb, f.hml, f.rmw, f.cma];
    let joined: Vec<([f64; 4], [f64; 4])> = ours.iter().filter_map(|(d, o)| Some((*o, theirs(french.get(d)?)))).collect();
    println!("{} months, {} to {}, ours (our listings) against French's\n", joined.len(),
             ours.keys().next().map(|d| d.to_string()).unwrap_or_default(), ours.keys().last().map(|d| d.to_string()).unwrap_or_default());
    println!("{:<6} {:>12} {:>12} {:>12}", "", "correlation", "ours a month", "French's");
    for (k, name) in ["SMB", "HML", "RMW", "CMA"].iter().enumerate() {
        let (a, b): (Vec<f64>, Vec<f64>) = joined.iter().map(|(o, t)| (o[k], t[k])).unzip();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (ma, mb) = (mean(&a), mean(&b));
        let cov: f64 = a.iter().zip(&b).map(|(x, y)| (x - ma) * (y - mb)).sum();
        let (va, vb): (f64, f64) = (a.iter().map(|x| (x - ma).powi(2)).sum(), b.iter().map(|y| (y - mb).powi(2)).sum());
        println!("{:<6} {:>12.2} {:>11.2}% {:>11.2}%", name, cov / (va * vb).sqrt(), 100.0 * ma, 100.0 * mb);
    }
    Ok(())
}
