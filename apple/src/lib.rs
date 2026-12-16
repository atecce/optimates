//! The apps' library: equities, and the local store the devices keep
//! (equities/sqlite), as one static library for uniffi. equities' own
//! exports come with it; this adds the store: open it in the app's
//! container, bring a company up to date from EDGAR through the app's
//! `Http`, and read its series (LRU.md: the device's cache).

use std::sync::{Arc, Mutex};

use equities::item::Source;
use equities::local::{latest, market, market_series_ids, reported, series, LocalSeries};
use equities::valuation::Market;
use equities::sources::edgar::sync::sync_issuer;
use equities::sources::fred::fred_series;
use equities::sources::edinet::sync::Edinet;
use equities::sources::mops::sync::sync_listing;
use equities::sources::tiingo::sync_prices;
use equities::sources::Http;
use equities::store::Store as _;
use equities::{Issuer, Ticker};

uniffi::setup_scaffolding!();

// Dates cross the FFI as equities declares them (days since 1970).
uniffi::use_remote_type!(equities::chrono::NaiveDate);

/// Which companies the device keeps: visits, marks, eviction (LRU.md).
pub mod cache;
/// The device's index of EDINET's day lists, to find Tokyo companies' reports.
pub mod edinet;
/// The device's habits (visits, marks) as the devices share them (iCloud).
pub mod habits;
/// A kept company valued by the published models.
pub mod models;
/// What fetches, as `async` methods on threads of Rust's own; and `keep`.
pub mod background;

pub use equities;

/// Why the local store couldn't do what was asked.
#[derive(Debug, uniffi::Error)]
pub enum LocalError {
    Store { message: String },
    Sync { message: String },
    /// The company isn't in the local store: sync it first.
    NotKept { ticker: String },
}

impl std::fmt::Display for LocalError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LocalError::Store { message } => write!(f, "the local store: {}", message),
            LocalError::Sync { message } => write!(f, "syncing: {}", message),
            LocalError::NotKept { ticker } => write!(f, "{} isn't kept on this device", ticker),
        }
    }
}

impl std::error::Error for LocalError {}

fn store_error(e: impl std::fmt::Display) -> LocalError {
    LocalError::Store { message: e.to_string() }
}

/// A kept listing's issuer, the source its reports are from, and the
/// issuer's id in the store: an SEC filer's (by CIK) from EDGAR, a Taiwan
/// company's (by MOPS code) from MOPS, a Japanese company's (by EDINET
/// code) from EDINET.
/// Whether the library itself carries `ticker`'s statements and closes
/// (compiled in: Apple's, NVIDIA's, Tesla's), so the device can show the
/// company without a sync or a network.
#[uniffi::export]
pub fn library_carries(ticker: String) -> bool {
    matches!(ticker.to_uppercase().as_str(), "AAPL" | "NVDA" | "TSLA")
}

/// One of a company's breakdowns from the library: its chart name
/// ("revenue:product=iPhone"), the line as people name it ("iPhone"), and
/// each quarter's end (seconds since 1970) and figure.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LibrarySeries {
    pub name: String,
    pub label: String,
    pub times: Vec<i64>,
    pub values: Vec<f64>,
}

impl LibrarySeries {
    fn of(s: &equities::breakdown::Series) -> LibrarySeries {
        LibrarySeries {
            name: s.charted_name(),
            label: s.name.to_string(),
            times: s.quarters.iter().map(|(d, _)| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()).collect(),
            values: s.quarters.iter().map(|(_, v)| *v).collect(),
        }
    }
}

/// The library's typed breakdowns of `ticker` (lib's companies' series):
/// Apple's, NVIDIA's, Tesla's products, regions and segments; Berkshire's
/// holdings and its businesses' earnings; JPMorgan's and Goldman's assets
/// and revenue by kind; none for others.
fn library_series(ticker: &str) -> Vec<equities::breakdown::Series> {
    use equities::companies::{aapl, brk, gs, jpm, nvda, tsla};
    match ticker.to_uppercase().as_str() {
        "AAPL" => aapl::breakdowns::series(),
        "NVDA" => nvda::breakdowns::series(),
        "TSLA" => tsla::breakdowns::series(),
        "BRK-A" | "BRK-B" | "BRK.A" | "BRK.B" | "BRK/A" | "BRK/B" => {
            // What it holds and owes its policyholders (its balance sheets),
            // then its holdings and its businesses' earnings.
            let mut all = brk::statements::series();
            all.extend(brk::holdings::series());
            all
        }
        "JPM" => jpm::statements::series(),
        "GS" => gs::breakdowns::series(),
        _ => Vec::new(),
    }
}

/// `ticker`'s revenue (and income, margin) by product, region and segment,
/// each quarter, from the library's own filed tables, typed (lib's
/// crate::breakdown): Apple's, NVIDIA's, Tesla's; none for others.
#[uniffi::export]
pub fn library_breakdowns(ticker: String) -> Vec<LibrarySeries> {
    library_series(&ticker).iter().map(LibrarySeries::of).collect()
}

/// A chart of a company's breakdowns, as the library composes it: its
/// title ("revenue by product, each quarter", "Data Center revenue by part,
/// each quarter", "deliveries by model, each quarter"), what its figures
/// count, and its lines, largest first by the latest quarter (another
/// measure's in its revenue's order).
#[derive(Debug, Clone, uniffi::Record)]
pub struct BreakdownPanel {
    pub title: String,
    pub unit: PanelUnit,
    pub lines: Vec<LibrarySeries>,
}

/// What a panel's figures count (lib's breakdown::Unit): money, percent
/// (a margin), or units (vehicles delivered).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PanelUnit { Money, Percent, Units }

/// `ticker`'s breakdown charts from the library (lib's breakdown::panels):
/// one per measure and axis, one per line's parts (NVIDIA's data center),
/// the lines it stopped filing left out. The view model of the company's
/// product line, geography and segment charts, for the companies the
/// library carries; none for others.
#[uniffi::export]
pub fn library_breakdown_panels(ticker: String) -> Vec<BreakdownPanel> {
    use equities::breakdown::{panels, Unit};
    panels(&library_series(&ticker)).iter().map(|p| BreakdownPanel {
        title: p.title(),
        unit: match p.measure.unit() { Unit::Money => PanelUnit::Money, Unit::Percent => PanelUnit::Percent, Unit::Units => PanelUnit::Units },
        lines: p.lines.iter().map(LibrarySeries::of).collect(),
    }).collect()
}

/// What a company does with its capital (lib's company::Business), which
/// decides what its page leads with: an operator's product lines,
/// geographies, margins and operating income; an asset manager's portfolio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Business { Operator, AssetManager }

/// What of a bank's deposits the money stock counts, each quarter's end
/// (lib's banking: its Call Reports by the Fed's H.6 definitions), in
/// dollars: M1's and M2's.
#[derive(Debug, Clone, uniffi::Record)]
pub struct MoneyCounted {
    /// The bank, as its charter names it.
    pub bank: String,
    pub times: Vec<i64>,
    pub m1: Vec<f64>,
    pub m2: Vec<f64>,
}

/// A statement as a table: a row a line (an item), a column a date.
#[derive(Debug, Clone, uniffi::Record)]
pub struct StatementTable {
    /// "income statement, each quarter".
    pub title: String,
    pub times: Vec<i64>,
    pub rows: Vec<StatementRow>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StatementRow {
    /// The item, in words ("Net cash provided by operating activities").
    pub label: String,
    /// Each column's value, where the statement reports the line.
    pub values: Vec<Option<f64>>,
}

/// An item's name in words: "NetCashProvidedByOperatingActivities", "Net
/// cash provided by operating activities".
fn item_words(item: equities::item::Item) -> String {
    let name = format!("{item:?}");
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 { out.push(' '); out.extend(c.to_lowercase()) } else { out.push(c) }
    }
    // lib's DepreciationAndAmoritization, spelled as the filings spell it.
    out.replace("amoritization", "amortization")
}

/// One statement's last `columns` periods of the kind `keep` takes, as a
/// table: its rows in the order the latest reports them.
fn statement_table(title: &str, statements: Vec<Vec<equities::item::Reported>>, keep: impl Fn(equities::Period) -> bool, columns: usize) -> Option<StatementTable> {
    let mut kept: Vec<Vec<equities::item::Reported>> = statements.into_iter()
        .filter(|s| s.first().is_some_and(|r| keep(r.p))).collect();
    kept.sort_by_key(|s| s[0].date);
    let kept: Vec<_> = kept.split_off(kept.len().saturating_sub(columns));
    let last = kept.last()?;
    let mut items: Vec<equities::item::Item> = last.iter().map(|r| r.item).collect();
    for s in &kept { for r in s { if !items.contains(&r.item) { items.push(r.item) } } }
    Some(StatementTable {
        title: title.to_string(),
        times: kept.iter().map(|s| s[0].date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()).collect(),
        rows: items.iter().map(|i| StatementRow {
            label: item_words(*i),
            values: kept.iter().map(|s| s.iter().find(|r| r.item == *i).map(|r| r.val)).collect(),
        }).collect(),
    })
}

/// `ticker`'s statements as the library types them, each a table of its
/// latest eight: its income statement's quarters (a 10-K's year left out:
/// its fourth quarter isn't filed), its balance sheet's quarter ends, its
/// cash flows' years (a 10-Q's are its year to date). Apple's, NVIDIA's,
/// Tesla's, Berkshire's and Goldman's; none for others.
#[uniffi::export]
pub fn library_statements(ticker: String) -> Vec<StatementTable> {
    use equities::companies::{aapl, brk, gs, jpm, nvda, tsla};
    use equities::Period;
    let (income, balance, flows): (Vec<_>, Vec<_>, Vec<_>) = match ticker.to_uppercase().as_str() {
        "AAPL" => (aapl::filed::income_statements().iter().map(|s| s.reported()).collect(),
                   aapl::filed::balance_sheets().iter().map(|s| s.reported()).collect(),
                   aapl::filed::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        "NVDA" => (nvda::filed::income_statements().iter().map(|s| s.reported()).collect(),
                   nvda::filed::balance_sheets().iter().map(|s| s.reported()).collect(),
                   nvda::filed::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        "TSLA" => (tsla::filed::income_statements().iter().map(|s| s.reported()).collect(),
                   tsla::filed::balance_sheets().iter().map(|s| s.reported()).collect(),
                   tsla::filed::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        "JPM" => (jpm::filed::income_statements().iter().map(|s| s.reported()).collect(),
                  jpm::filed::balance_sheets().iter().map(|s| s.reported()).collect(),
                  jpm::filed::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        "GS" => (gs::filed::income_statements().iter().map(|s| s.reported()).collect(),
                 gs::filed::balance_sheets().iter().map(|s| s.reported()).collect(),
                 gs::filed::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        "BRK-A" | "BRK-B" | "BRK.A" | "BRK.B" | "BRK/A" | "BRK/B" =>
            (brk::statements::income_statements().iter().map(|s| s.reported()).collect(),
             brk::statements::balance_sheets().iter().map(|s| s.reported()).collect(),
             brk::statements::cash_flow_statements().iter().map(|s| s.reported()).collect()),
        _ => return Vec::new(),
    };
    [
        statement_table("income statement, each quarter", income, |p| p == Period::ThreeMonths, 8),
        statement_table("balance sheet, each quarter's end", balance, |p| p == Period::PointInTime, 8),
        statement_table("cash flows, each year", flows, |p| p == Period::TwelveMonths, 8),
    ].into_iter().flatten().collect()
}

/// What M1 and M2 count of the largest banks' deposits (lib's banking:
/// their Call Reports): the ten largest together (each from when it
/// reported: Morgan Stanley's from 1990, Goldman Sachs's from 2008), then
/// JPMorgan Chase Bank's alone, from 1984.
#[uniffi::export]
pub fn library_money_counted() -> Vec<MoneyCounted> {
    let time = |d: &chrono::NaiveDate| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
    let together = equities::banking::money_counted();
    let jpm = equities::companies::jpm::statements::money_counted();
    vec![
        MoneyCounted {
            bank: format!("the {} largest banks", equities::banking::BANKS.len()),
            times: together.iter().map(|c| time(&c.0)).collect(),
            m1: together.iter().map(|c| c.1).collect(),
            m2: together.iter().map(|c| c.2).collect(),
        },
        MoneyCounted {
            bank: "JPMorgan Chase Bank".into(),
            times: jpm.iter().map(|c| time(&c.0)).collect(),
            m1: jpm.iter().map(|c| c.1).collect(),
            m2: jpm.iter().map(|c| c.2).collect(),
        },
    ]
}

/// `ticker`'s business, as the library's module for it declares it; none
/// for a company the library doesn't carry.
#[uniffi::export]
pub fn library_business(ticker: String) -> Option<Business> {
    use equities::company::{business, Business as B};
    let cik = match ticker.to_uppercase().as_str() {
        "AAPL" => 320193,
        "NVDA" => 1045810,
        "TSLA" => 1318605,
        "BRK-A" | "BRK-B" | "BRK.A" | "BRK.B" | "BRK/A" | "BRK/B" => 1067983,
        "GS" => 886982,
        "JPM" => 19617,
        _ => return None,
    };
    business(equities::Issuer::Sec(cik)).map(|b| match b { B::Operator => Business::Operator, B::AssetManager => Business::AssetManager })
}

/// `ticker`'s closes as traded from the library itself, where it has them
/// (Apple's, NVIDIA's, Tesla's: lib's companies' actual_closes, compiled
/// in, with their splits), then `stored`'s for the days after: the device
/// needs no sync, no network, for those companies' history. Other tickers:
/// `stored`.
fn compiled_prices(ticker: &str, stored: Vec<equities::store::Price>) -> Vec<equities::store::Price> {
    use equities::companies::{aapl, nvda, tsla};
    let (closes, splits) = match ticker {
        "AAPL" => (aapl::actual_closes(), aapl::SPLITS),
        "NVDA" => (nvda::actual_closes(), nvda::SPLITS),
        "TSLA" => (tsla::actual_closes(), tsla::SPLITS),
        _ => return stored,
    };
    let Some(&(last, _)) = closes.last() else { return stored };
    let last = equities::prices::date(last);
    closes.iter().map(|&(day, close)| {
        let date = equities::prices::date(day);
        let split_factor = splits.iter().find(|(d, _)| *d == date).map(|(_, r)| *r).unwrap_or(1.0);
        equities::store::Price { ticker: ticker.to_string(), date, close, adj_close: None, split_factor, dividend: 0.0 }
    }).chain(stored.into_iter().filter(|p| p.date > last)).collect()
}

/// `stored` (a ticker's reported items from the store) with the library's
/// own filed statements first, where it has them (Apple's, NVIDIA's,
/// Tesla's: lib's companies' filed_reported, compiled in; local::with_filed).
fn compiled_reported(ticker: &str, stored: Vec<equities::item::Reported>) -> Vec<equities::item::Reported> {
    use equities::companies::{aapl, nvda, tsla};
    let filed = match ticker {
        "AAPL" => aapl::filed_reported(),
        "NVDA" => nvda::filed_reported(),
        "TSLA" => tsla::filed_reported(),
        _ => return stored,
    };
    equities::local::with_filed(stored, filed)
}

/// `ticker`'s issuer and the reports kept of it; for a company the library
/// carries (Apple, NVIDIA, Tesla) not kept here, its issuer and no
/// reports: its statements and closes are the library's own.
fn issuer_and_reports(store: &mut sqlite::Store, ticker: &str) -> Result<(Issuer, Source, Vec<equities::listing::Report>), LocalError> {
    use equities::companies::{aapl, nvda, tsla};
    match kept_issuer(store, ticker) {
        Ok((issuer, source, id)) => Ok((issuer, source, store.reports(id, source.as_str()).map_err(store_error)?)),
        Err(not_kept) => match ticker {
            "AAPL" => Ok((aapl::ISSUERS[0], Source::Edgar, Vec::new())),
            "NVDA" => Ok((nvda::ISSUERS[0], Source::Edgar, Vec::new())),
            "TSLA" => Ok((tsla::ISSUERS[0], Source::Edgar, Vec::new())),
            _ => Err(not_kept),
        },
    }
}

fn kept_issuer(store: &mut sqlite::Store, ticker: &str) -> Result<(Issuer, Source, i32), LocalError> {
    let not_kept = || LocalError::NotKept { ticker: ticker.to_string() };
    let listing = store.listing(ticker).map_err(store_error)?.ok_or_else(not_kept)?;
    let issuer = store.issuer(listing.issuer_id).map_err(store_error)?.ok_or_else(not_kept)?;
    if let Some(cik) = issuer.cik {
        return Ok((Issuer::Sec(cik as u64), Source::Edgar, issuer.id));
    }
    if let Some(code) = issuer.edinet_code.as_deref().and_then(Issuer::edinet_code) {
        return Ok((code, Source::Edinet, issuer.id));
    }
    let code = issuer.mops_code.as_deref().and_then(|c| c.parse().ok()).ok_or_else(not_kept)?;
    Ok((Issuer::Mops(code), Source::Mops, issuer.id))
}

/// Hears a sync's progress, a line per filing read.
#[uniffi::export(with_foreign)]
pub trait SyncProgress: Send + Sync {
    fn line(&self, text: String);
}

/// What a sync did.
#[derive(Clone, Debug, uniffi::Record)]
pub struct SyncSummary {
    pub name: String,
    pub filings: u32,
    pub without_statements: u32,
    pub facts: u32,
    pub failures: Vec<String>,
}

/// The device's store of companies: a SQLite file in the app's container.
#[derive(uniffi::Object)]
pub struct LocalStore {
    store: Mutex<sqlite::Store>,
}

#[uniffi::export]
impl LocalStore {
    /// Open (or create) the store at `path`.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<LocalStore>, LocalError> {
        let store = sqlite::Store::open(&path).map_err(store_error)?;
        cache::prepare(&store.db).map_err(store_error)?;
        habits::prepare(&store.db).map_err(store_error)?;
        edinet::prepare(&store.db).map_err(store_error)?;
        Ok(Arc::new(LocalStore { store: Mutex::new(store) }))
    }

    /// Whether `ticker`'s company is kept here.
    pub fn has(&self, ticker: String) -> Result<bool, LocalError> {
        Ok(self.store.lock().unwrap().listing(&ticker.to_uppercase()).map_err(store_error)?.is_some())
    }

    /// `ticker`'s series kept here: each item of `items` ("Revenue") in each
    /// of `periods` ("3m", "12m", "pit") that has data, as the API serves
    /// them (equities::local).
    pub fn series(&self, ticker: String, items: Vec<String>, periods: Vec<String>) -> Result<Vec<LocalSeries>, LocalError> {
        let ticker = ticker.to_uppercase();
        let mut store = self.store.lock().unwrap();
        let (issuer, source, reports) = issuer_and_reports(&mut store, &ticker)?;
        let read = latest(compiled_reported(&ticker, reported(Ticker::new(&ticker), issuer, source, reports)));
        Ok(series(&read, &items, &periods))
    }
}

/// What fetches, blocking: the apps call these as `async` methods, each run
/// on a thread of Rust's own (background.rs); Rust's own callers (the
/// examples) call them directly.
impl LocalStore {
    /// Bring `ticker`'s company up to date from EDGAR through `http`, with
    /// `contact` as the User-Agent the SEC asks for.
    pub fn sync_edgar_now(&self, http: Arc<dyn Http>, contact: String, ticker: String,
                          progress: Arc<dyn SyncProgress>) -> Result<SyncSummary, LocalError> {
        let mut store = self.store.lock().unwrap();
        let s = sync_issuer(http, &mut *store, &contact, &ticker.to_uppercase(), &mut |line| progress.line(line.to_string()))
            .map_err(|message| LocalError::Sync { message })?;
        Ok(SyncSummary { name: s.name, filings: s.filings as u32, without_statements: s.without_statements as u32,
                         facts: s.facts as u32, failures: s.failures })
    }

    /// Bring `ticker`'s company up to date from its own register: MOPS for
    /// a Taipei listing ("2330.TW"), EDINET for a Tokyo one (from the index,
    /// with `edinet_key`), EDGAR for the rest (with `contact` as the SEC's
    /// User-Agent).
    pub fn sync_now(&self, http: Arc<dyn Http>, contact: String, edinet_key: Option<String>, ticker: String,
                    progress: Arc<dyn SyncProgress>) -> Result<SyncSummary, LocalError> {
        let ticker = ticker.to_uppercase();
        let mut line = |l: &str| progress.line(l.to_string());
        let s = if ticker.ends_with(".TW") {
            let mut store = self.store.lock().unwrap();
            sync_listing(http, &mut *store, &ticker, chrono::Local::now().date_naive(), &mut line)
        } else if ticker.ends_with(".T") {
            // Its reports as the EDINET index has found them so far
            // (index_edinet), with the user's key.
            let key = edinet_key.ok_or(LocalError::Sync { message: "EDINET needs an API key".into() })?;
            let mut store = self.store.lock().unwrap();
            let reports = edinet::reports(&store.db, &ticker)?;
            Edinet::new(http, &key).sync_reports(&mut *store, &ticker, &reports, &mut line)
        } else {
            return self.sync_edgar_now(http, contact, ticker, progress);
        }.map_err(|message| LocalError::Sync { message })?;
        Ok(SyncSummary { name: s.name, filings: s.filings as u32, without_statements: s.without_statements as u32,
                         facts: s.facts as u32, failures: s.failures })
    }

    /// Bring `ticker`'s prices up to date from Tiingo through `http`, with
    /// the user's own `key`: the whole history the first time, then the
    /// days since. The company must be kept (synced first). Returns the
    /// days added.
    pub fn sync_prices_now(&self, http: Arc<dyn Http>, key: String, ticker: String) -> Result<u32, LocalError> {
        let ticker = ticker.to_uppercase();
        let mut store = self.store.lock().unwrap();
        if store.listing(&ticker).map_err(store_error)?.is_none() {
            return Err(LocalError::NotKept { ticker });
        }
        let today = chrono::Local::now().date_naive();
        sync_prices(http, &mut *store, &key, &ticker, today).map(|n| n as u32).map_err(|message| LocalError::Sync { message })
    }

    /// `ticker`'s daily market values from the prices and reports kept here,
    /// valued as the server values them (equities::local::market), with the
    /// FRED series that takes fetched through `http` (without them, no cost
    /// of equity or model price-to-book). The prices are the library's
    /// compiled closes where it has them (compiled_prices), the store's for
    /// the days since. Empty without prices.
    pub fn market_now(&self, http: Arc<dyn Http>, ticker: String) -> Result<Vec<Market>, LocalError> {
        let ticker = ticker.to_uppercase();
        let (issuer, source, prices, reports) = {
            let mut store = self.store.lock().unwrap();
            let (issuer, source, reports) = issuer_and_reports(&mut store, &ticker)?;
            let prices = compiled_prices(&ticker, store.prices(&ticker).map_err(store_error)?);
            (issuer, source, prices, reports)
        };
        if prices.is_empty() { return Ok(Vec::new()) }
        let ids = market_series_ids(issuer).into_iter().map(String::from).collect();
        let fred: Vec<(String, stats::Series)> = futures::executor::block_on(fred_series(http, ids)).into_iter().filter(|s| s.error.is_none()).map(|s| {
            let points = s.points.iter().filter_map(|p| Some((chrono::DateTime::from_timestamp(p.time as i64, 0)?.date_naive(), p.value)));
            (s.id, stats::Series::new(points))
        }).collect();
        let t = Ticker::new(&ticker);
        Ok(market(t, issuer, &prices, &compiled_reported(&ticker, reported(t, issuer, source, reports)), &fred))
    }
}

#[cfg(test)]
mod tests {
    use super::compiled_prices;

    /// Each typed company's three statements, up to eight columns, every
    /// row with a figure in its latest column or an earlier one; none for
    /// a company the library doesn't type.
    #[test]
    fn statements_of_the_typed_companies() {
        for t in ["AAPL", "NVDA", "TSLA", "BRK-B", "GS", "JPM"] {
            let tables = super::library_statements(t.to_string());
            assert_eq!(tables.len(), 3, "{t}: {:?}", tables.iter().map(|s| &s.title).collect::<Vec<_>>());
            for s in &tables {
                assert!((2..=8).contains(&s.times.len()), "{t} {}: {} columns", s.title, s.times.len());
                assert!(s.times.windows(2).all(|w| w[0] < w[1]), "{t} {}", s.title);
                assert!(s.rows.len() >= 4, "{t} {}: {} rows", s.title, s.rows.len());
                for r in &s.rows {
                    assert_eq!(r.values.len(), s.times.len());
                    assert!(r.values.iter().any(|v| v.is_some()), "{t} {} {}", s.title, r.label);
                }
            }
            eprintln!("{t}: {}", tables.iter().map(|s| format!("{} ({} rows)", s.title, s.rows.len())).collect::<Vec<_>>().join("; "));
        }
        assert!(super::library_statements("MSFT".to_string()).is_empty());
    }

    /// The breakdown charts the library composes: Apple's by product and
    /// by region, its regions' operating income; Tesla's segments'
    /// margins in percent; none for a company it doesn't carry. Each line's
    /// chart name is the one library_breakdowns puts its points under.
    #[test]
    fn breakdown_panels() {
        let apple = super::library_breakdown_panels("AAPL".into());
        let titles: Vec<&str> = apple.iter().map(|p| p.title.as_str()).collect();
        for t in ["revenue by product, each quarter", "revenue by geography, each quarter", "operating income by geography, each quarter"] {
            assert!(titles.contains(&t), "{titles:?}");
        }
        let products = apple.iter().find(|p| p.title.starts_with("revenue by product")).unwrap();
        assert_eq!(products.lines[0].label, "iPhone");
        assert!(products.lines.iter().all(|l| l.name == format!("revenue:product={}", l.label)));
        assert!(!products.lines.iter().any(|l| l.label == "iPod"));
        let tesla = super::library_breakdown_panels("tsla".into());
        assert!(tesla.iter().any(|p| p.unit == super::PanelUnit::Percent && p.title == "gross margin (%) by segment, each quarter"));
        assert!(tesla.iter().any(|p| p.unit == super::PanelUnit::Units && p.title == "deliveries by model, each quarter"));
        assert!(super::library_breakdown_panels("MSFT".into()).is_empty());
        use super::{library_business, Business::*};
        assert_eq!(library_business("aapl".into()), Some(Operator));
        assert_eq!(library_business("BRK-B".into()), Some(AssetManager));
        assert_eq!(library_business("JPM".into()), Some(AssetManager));
        assert_eq!(library_business("MSFT".into()), None);
        let berkshire = super::library_breakdown_panels("BRK-B".into());
        let titles: Vec<&str> = berkshire.iter().map(|p| p.title.as_str()).collect();
        // What it holds, its float, its holdings, then what its businesses earn.
        assert_eq!(&titles[..3], ["assets by kind, each quarter", "float by kind, each quarter", "holdings at fair value by industry, each quarter"], "{titles:?}");
        assert!(berkshire.iter().all(|p| p.unit == super::PanelUnit::Money));
        for bank in ["JPM", "GS"] {
            assert_eq!(super::library_business(bank.into()), Some(AssetManager), "{bank}");
        }
        let titles = |t: &str| super::library_breakdown_panels(t.into()).into_iter().map(|p| p.title).collect::<Vec<_>>();
        // JPMorgan's deposits by what the money stock counts, from its bank's
        // Call Reports; Goldman's bank isn't read.
        assert_eq!(titles("JPM"), ["assets by kind, each quarter", "deposits by kind, each quarter", "revenue by kind, each quarter"]);
        assert_eq!(titles("GS"), ["assets by kind, each quarter", "revenue by kind, each quarter"]);
        let counted = super::library_money_counted();
        assert_eq!(counted.iter().map(|c| c.bank.as_str()).collect::<Vec<_>>(), ["the 10 largest banks", "JPMorgan Chase Bank"]);
        for c in &counted {
            assert!(c.times.len() >= 170 && c.m1.len() == c.times.len() && c.m2.len() == c.times.len(), "{}", c.bank);
            assert!(c.m1.iter().zip(&c.m2).all(|(m1, m2)| 0.0 < *m1 && 0.0 < *m2), "{}", c.bank);
        }
        // The ten together count more than JPMorgan's alone, each quarter.
        let (all, jpm) = (&counted[0], &counted[1]);
        for (t, m2) in jpm.times.iter().zip(&jpm.m2) {
            let i = all.times.iter().position(|u| u == t).unwrap();
            assert!(all.m2[i] > *m2);
        }
    }

    /// Where the closes are compiled in (this workspace's
    /// .cargo/config.toml), Tesla's come from the library, its 5-for-1
    /// split on its day, and the store's only after them; another ticker's
    /// are the store's.
    #[test]
    fn compiled_closes_come_first() {
        let prices = compiled_prices("TSLA", Vec::new());
        if prices.is_empty() { return } // a build without the closes
        let split = chrono::NaiveDate::from_ymd_opt(2020, 8, 31).unwrap();
        assert_eq!(prices.iter().find(|p| p.date == split).map(|p| p.split_factor), Some(5.0));
        let later = equities::store::Price { ticker: "TSLA".into(), date: prices.last().unwrap().date + chrono::Duration::days(1),
                                            close: 1.0, adj_close: None, split_factor: 1.0, dividend: 0.0 };
        let earlier = equities::store::Price { date: prices[0].date, ..later.clone() };
        let merged = compiled_prices("TSLA", vec![earlier, later.clone()]);
        assert_eq!(merged.len(), prices.len() + 1);
        assert_eq!(merged.last(), Some(&later));
        assert_eq!(compiled_prices("MSFT", vec![later.clone()]), vec![later]);
    }
}
