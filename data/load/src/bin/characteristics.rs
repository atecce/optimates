//! The characteristics' breakpoints at every month-end (lib's
//! equities::characteristics): each listing's size, book-to-market,
//! profitability and investment from what it had filed by then, and each
//! characteristic's percentiles across the listings, written as the file
//! the apps read (equities::characteristics::read_breakpoints) to place the
//! company on screen.
//!
//!     load-characteristics [FILE]      # default: data/load/published/characteristics.json
//!
//! Then published as the asset of the `characteristics` release of
//! atecce/optimates (nightly/derived.sh), where the apps fetch it.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use chrono::NaiveDate;
use equities::characteristics::{characteristics, distribution, write_breakpoints, Breakpoints, Characteristics};
use equities::listing::Report;
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let out = std::env::args().nth(1).map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("published/characteristics.json"));
    let mut db = Client::connect(&load::default_url(), NoTls)?;

    // Every listing's reports of the three items, from its own source (the
    // rule of equities::listing::Source, in SQL for one query), by ticker, in
    // every currency: each is matched to its market's below.
    let mut reports: HashMap<String, Vec<Report>> = HashMap::new();
    for r in db.query(
        "SELECT l.ticker, f.item, f.period, f.period_end, f.currency::text, f.value, g.filed_at, g.accession
         FROM listing l JOIN fact f USING (issuer_id) JOIN filing g USING (accession)
         WHERE NOT f.derived AND f.item IN ('StockholdersEquity', 'TotalAssets', 'OperatingIncome')
           AND g.source = CASE WHEN l.ticker LIKE '%.TW' THEN 'mops' WHEN l.ticker LIKE '%.T' THEN 'edinet' ELSE 'edgar' END", &[])? {
        let ticker: String = r.get(0);
        reports.entry(ticker).or_default().push(Report {
            item: r.get(1), period: r.get(2), period_end: r.get(3), currency: r.get::<_, String>(4).trim().to_string(),
            value: r.get(5), filed_at: r.get(6), accession: r.get(7),
        });
    }

    // Each listing's market value on each month's last market day since 2010.
    let mut months: BTreeMap<NaiveDate, Vec<(String, f64, String)>> = BTreeMap::new();
    for r in db.query(
        "SELECT DISTINCT ON (ticker, date_trunc('month', date)) date, ticker, market_cap, currency::text
         FROM market WHERE date >= '2010-01-01' AND market_cap > 0
         ORDER BY ticker, date_trunc('month', date), date DESC", &[])? {
        months.entry(r.get(0)).or_default().push((r.get(1), r.get(2), r.get::<_, String>(3).trim().to_string()));
    }
    // A month's rows under its last market day across listings.
    let mut by_month: BTreeMap<(i32, u32), (NaiveDate, Vec<(String, f64, String)>)> = BTreeMap::new();
    for (date, rows) in months {
        use chrono::Datelike;
        let e = by_month.entry((date.year(), date.month())).or_insert((date, Vec::new()));
        e.0 = e.0.max(date);
        e.1.extend(rows);
    }

    let mut all = Vec::new();
    for (_, (date, rows)) in by_month {
        let mut each: Vec<(Characteristics, bool)> = Vec::new();
        for (ticker, cap, currency) in rows {
            let Some(rs) = reports.get(&ticker) else { continue };
            let same: Vec<Report> = rs.iter().filter(|r| r.currency == currency).cloned().collect();
            each.push((characteristics(&same, Some(cap), date), currency == "USD"));
        }
        let pick = |f: fn(&Characteristics) -> Option<f64>, usd_only: bool| distribution(
            each.iter().filter(|(_, usd)| *usd || !usd_only).filter_map(|(c, _)| f(c)).collect());
        all.push(Breakpoints {
            date: date.to_string(),
            size: pick(|c| c.size, true),
            book_to_market: pick(|c| c.book_to_market, false),
            profitability: pick(|c| c.profitability, false),
            investment: pick(|c| c.investment, false),
        });
    }

    if let Some(dir) = out.parent() { std::fs::create_dir_all(dir)? }
    let text = write_breakpoints(&all);
    std::fs::write(&out, &text)?;
    let last = all.last().ok_or("no month-ends")?;
    let n = |d: &Option<equities::characteristics::Distribution>| d.as_ref().map_or(0, |d| d.n);
    println!("{} month-ends, {} to {}: {} ({} KB)", all.len(), all[0].date, last.date, out.display(), text.len() / 1024);
    println!("latest: size {} listings, book-to-market {}, profitability {}, investment {}",
             n(&last.size), n(&last.book_to_market), n(&last.profitability), n(&last.investment));
    Ok(())
}
