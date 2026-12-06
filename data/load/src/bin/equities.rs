//! The equities batch job: each company's filings (EDGAR, EDINET, MOPS
//! caches) and prices (tiingo) read, passed through `equities` (items,
//! derived quarters, valuation), and written to Postgres, one company at a
//! time. Run nightly by nightly/run.sh and by sp500/run.sh.
//!
//!     load-equities AAPL TM 7203.T          # read, derive, value, write
//!     load-equities --list sp500/all.txt    # a list's tickers
//!     load-equities CIK38009 CIK804269       # filers with no ticker (captive
//!                                            # lenders): issuer, filings, facts
//!     load-equities YHOO=CIK1011006         # a listing gone: its old ticker
//!                                            # and its filer (prices from the
//!                                            # tiingo cache under the ticker)
//!     load-equities --dry-run AAPL          # the series, printed, nothing written
//!     load-equities --dump [--latest] AAPL  # every value read, one a line
//!
//! The tickers are given, always: there is no default list. (--postgres and
//! --postgres-only are accepted and change nothing: Postgres is the only
//! store since InfluxDB was retired.)
//!
//! It was the root package's src/main.rs; it lives with the other jobs that
//! read a source and write Postgres (load-fred, load-plaid, ...), so the
//! root crate is a library and equities needs none of the IO.

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let flag = |f: &str| std::env::args().any(|a| a == f);
    let dry_run = flag("--dry-run");
    let dump = flag("--dump");
    // Every version of every value, with its filing, to Postgres.
    let postgres = true;

    // Tickers from the command line, and from --list files (one or more a
    // line, # comments), as nightly/run.sh reads them.
    let mut symbols = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--list" {
            let path = args.next().ok_or("--list needs a file")?;
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path, e))?;
            symbols.extend(text.lines().map(|l| l.split('#').next().unwrap_or("").to_string())
                .flat_map(|l| l.split(|c: char| c.is_whitespace() || c == ',').map(str::to_string).collect::<Vec<_>>())
                .filter(|s| !s.is_empty()));
        } else if !arg.starts_with("--") {
            symbols.push(arg);
        }
    }
    let mut tickers = Vec::new();
    // Listings gone (YHOO=CIK1011006): the filer each was, by ticker.
    let mut former: std::collections::HashMap<equities::Ticker, u64> = std::collections::HashMap::new();
    for s in symbols {
        if let Some((t, c)) = s.split_once('=') {
            let cik = unlisted_cik(c).ok_or_else(|| format!("not TICKER=CIK…: {}", s))?;
            let t = t.parse::<equities::Ticker>().map_err(|_| format!("not a ticker symbol: {}", t))?;
            former.insert(t, cik);
            tickers.push(t);
            continue;
        }
        // CIK38009: a filer with no ticker, by its CIK. The label stands in
        // for a ticker in memory; no listing is written.
        if let Some(cik) = unlisted_cik(&s) {
            tickers.push(format!("CIK{}", cik).parse::<equities::Ticker>().map_err(|_| format!("CIK too long: {}", s))?);
            continue;
        }
        match s.parse::<equities::Ticker>() {
            Ok(t) => tickers.push(t),
            Err(_) => return Err(format!("not a ticker symbol: {}", s).into()),
        }
    }
    if tickers.is_empty() {
        return Err("usage: load-equities [--dry-run | --dump [--latest]] [--list FILE] TICKER ...".into());
    }

    let cache = edgar::Cache::new(edgar::Cache::default_dir());
    let japan = edinet::Cache::new(edinet::Cache::default_dir());
    let taiwan = mops::Cache::new(mops::Cache::default_dir());
    // Taipei companies' names, from the exchange's open data cached beside
    // the reports (mops/cache/twse-listed.json, equities::sources::mops::names):
    // without it they're named by their tickers, as before.
    let taipei: std::collections::BTreeMap<String, String> = std::fs::read_to_string(taiwan.dir().join("twse-listed.json")).ok()
        .and_then(|j| equities::sources::mops::names::parse(&j).map_err(|e| eprintln!("twse-listed.json: {}", e)).ok())
        .map(|n| n.into_iter().map(|(code, names)| (code, names.display())).collect()).unwrap_or_default();
    let prices = tiingo::Cache::new(tiingo::Cache::default_dir());

    // One company at a time: read, derive, write, then the next, so what's
    // written shows as it goes, an interruption loses one company, and memory
    // stays flat however long the list. (Every step below works per ticker.)
    // --dump and --dry-run print everything together, so they collect it.
    let collect = dump || dry_run;
    let mut db = if postgres && !collect { Some(open_store()?) } else { None };
    let (mut all_items, mut all_market) = (Vec::new(), Vec::new());
    let mut totals = Totals::default();
    // The 10-year Treasury yield, daily (FRED DGS10): the valuation model's
    // cost of equity. Without it, no model values.
    let ten_year = load::sources::fred_series("DGS10").unwrap_or_else(|e| {
        eprintln!("no DGS10 ({}): market values without the model", e);
        stats::Series::default()
    });

    for equity in tickers {
        let mut items = Vec::new();
        // Tokyo tickers ("7203.T") come from EDINET, the rest from EDGAR.
        let read = if let Some(cik) = unlisted_cik(equity.as_str()).or_else(|| former.get(&equity).copied()) {
            eprintln!("{}: CIK {}{}", equity, cik, if former.contains_key(&equity) { ", a listing gone" } else { ", no listing" });
            load::sources::edgar_cik(&cache, cik, equity).map(|c| read_company(equity, "EDGAR", c, &mut items))
        } else if is_mops(equity) {
            read_mops(&taiwan, equity, &mut items)
        } else if is_edinet(equity) {
            read_edinet(&japan, equity, &mut items)
        } else {
            read_edgar(&cache, equity, &mut items)
        };
        if let Err(e) = read {
            eprintln!("{}: {}", equity, e);
        }
        if items.is_empty() {
            continue;
        }
        // Who the listing lists: the company modules are found by issuer.
        let issuer = match unlisted_cik(equity.as_str()).or_else(|| former.get(&equity).copied()) {
            Some(cik) => Some(equities::Issuer::Sec(cik)),
            None => load::sources::issuer(&cache, &japan, equity)
                .map_err(|e| eprintln!("{}: no issuer ({}): no company module", equity, e)).ok(),
        };
        if let Some(i) = issuer { equities::company::correct(i, &mut items) }
        equities::merge_nearby_dates(&mut items);
        equities::expenses_positive(&mut items);
        equities::derive_quarters(&mut items);
        equities::derive_bank_revenue(&mut items);
        equities::derive_net_income(&mut items);
        let mut book = equities::book_value_per_share(&items);
        items.append(&mut book);

        // Daily market values, if the tiingo cache has the ticker's prices.
        // What the company's module adds for its valuation (TSMC's quarters
        // in dollars), ahead of what it reported.
        // A sibling listing's reports too, when the module names one (TSM:
        // TSMC's Taipei listing, for its quarters).
        let mut sibling = Vec::new();
        if let Some(other) = issuer.and_then(equities::company::valued_with).filter(|o| *o != equity) {
            let read = if is_mops(other) { read_mops(&taiwan, other, &mut sibling) }
                       else if is_edinet(other) { read_edinet(&japan, other, &mut sibling) }
                       else { read_edgar(&cache, other, &mut sibling) };
            if let Err(e) = read { eprintln!("{}: {}", other, e) }
            equities::merge_nearby_dates(&mut sibling);
            equities::derive_quarters(&mut sibling);
            sibling.extend(items.iter().cloned());
        }
        // The FRED series its valuation needs, from the fred cache.
        let mut series = equities::company::SeriesById::new();
        for id in issuer.map(equities::company::valuation_series).unwrap_or_default() {
            match load::sources::fred_series(id) {
                Ok(s) => { series.insert(id, s); }
                Err(e) => eprintln!("{}: no {} ({}): valued without it", equity, id, e),
            }
        }
        let valued: Vec<_> = issuer.map(|i| equities::company::valuation_items(i, if sibling.is_empty() { &items } else { &sibling }, &series))
            .unwrap_or_default().into_iter().chain(items.iter().cloned()).collect();
        // Its closes and splits, if the tiingo cache has the ticker.
        let company_prices = prices.prices(equity.as_str()).ok();
        let market = company_prices.as_deref().map(load::sources::closes_and_splits)
            .map(|(closes, splits)| equities::valuation::market(equity, &closes, &splits, &valued, &ten_year)).unwrap_or_default();
        if let Some(last) = market.last() {
            eprintln!("{}: market cap {:.1}B on {}{}{}{}", equity, last.market_cap / 1e9, last.date,
                last.price_to_book().map(|pb| format!(", price-to-book {:.2}", pb)).unwrap_or_default(),
                last.return_on_equity().map(|r| format!(", ROE {:.1}%", r * 100.0)).unwrap_or_default(),
                last.earnings_yield().map(|e| format!(", earnings yield {:.1}%", e * 100.0)).unwrap_or_default());
        }

        if collect {
            all_items.append(&mut items);
            all_market.extend(market);
            continue;
        }
        if let Some(db) = db.as_mut() {
            match write_company(db, &cache, &japan, &taipei, equity, former.get(&equity).copied(), &items, company_prices.as_deref(), &market) {
                Ok(t) => totals.add(t),
                Err(e) => eprintln!("postgres: {}: {}", equity, e),
            }
        }
    }

    // Every item read, one per line, sorted: for diffing the output of two versions.
    if dump {
        let items = if flag("--latest") { latest(all_items) } else { all_items };
        let mut lines: Vec<String> = items.iter()
            .map(|it| format!("{}\t{}\t{}\t{}\t{}\t{}", it.ticker, it.date, it.p, it.item, it.currency, it.val))
            .collect();
        lines.sort();
        lines.dedup();
        println!("{}", lines.join("\n"));
        return Ok(());
    }
    if dry_run {
        print_series(&all_items, flag("--cash-flow"));
        return Ok(());
    }

    if postgres {
        println!("Successfully wrote {} companies, {} filings, {} facts, {} price days, {} market days to Postgres",
            totals.companies, totals.filings, totals.facts, totals.prices, totals.market);
    }
    Ok(())
}

/// What a run wrote, for its summary.
#[derive(Default)]
struct Totals {
    companies: usize,
    filings: usize,
    facts: usize,
    prices: usize,
    market: usize,
}

impl Totals {
    fn add(&mut self, t: Totals) {
        self.companies += t.companies;
        self.filings += t.filings;
        self.facts += t.facts;
        self.prices += t.prices;
        self.market += t.market;
    }
}

/// Write each company read to Postgres: its issuer and listing, its filings
/// and every value they reported, its prices and market values.
/// The store, with its schema up to date and the items table in step with
/// the Rust enum.
fn open_store() -> Result<load::Store, Box<dyn Error>> {
    let mut db = load::Store::connect(&load::default_url())?;
    for m in db.migrate()? {
        eprintln!("postgres: applied migration {}", m);
    }
    db.sync_items()?;
    Ok(db)
}

/// One company to Postgres: issuer and listing, its filings and every
/// version of every value, its prices and market values, each in its own
/// transaction.
fn write_company(db: &mut load::Store, edgar: &edgar::Cache, edinet: &edinet::Cache, taipei: &std::collections::BTreeMap<String, String>, ticker: equities::Ticker, former: Option<u64>,
                 items: &[equities::item::Reported], prices: Option<&[tiingo::Price]>,
                 market: &[equities::valuation::Market]) -> Result<Totals, Box<dyn Error>> {
    if let Some(cik) = unlisted_cik(ticker.as_str()) {
        // An issuer only: no listing, so no prices or market values.
        let name = edgar.company(cik).ok().map(|i| i.name);
        let issuer = db.write_issuer(&load::Company { ticker: ticker.as_str().to_string(), name, cik: Some(cik as i64),
            edinet_code: None, mops_code: None, exchange: None, currency: "USD".to_string() })?;
        let (filings, facts) = db.write_facts(issuer, items)?;
        return Ok(Totals { companies: 1, filings, facts, ..Default::default() });
    }
    let company = match former {
        // A listing gone: refused if its ticker lists another filer now (a
        // ticker reused), which writing it would take from them.
        Some(cik) => {
            if let Some(now) = db.listing_cik(ticker.as_str())? {
                if now != Some(cik as i64) { return Err(format!("{} lists CIK {:?} now: not taken for CIK {}", ticker, now, cik).into()) }
            }
            load::Company { ticker: ticker.as_str().to_string(), name: edgar.company(cik).ok().map(|i| i.name), cik: Some(cik as i64),
                edinet_code: None, mops_code: None, exchange: None, currency: "USD".to_string() }
        }
        None => company(edgar, edinet, taipei, ticker)?,
    };
    let issuer = db.write_company(&company)?;
    let (filings, facts) = db.write_facts(issuer, items)?;
    let prices = match prices { Some(p) => db.write_prices(ticker.as_str(), p)?, None => 0 };
    let market = db.write_market(market)?;
    db.mark_written(ticker.as_str())?;
    Ok(Totals { companies: 1, filings, facts, prices, market, ..Default::default() })
}

/// What the caches know of a listing's issuer.
fn company(edgar: &edgar::Cache, edinet: &edinet::Cache, taipei: &std::collections::BTreeMap<String, String>, t: equities::Ticker) -> Result<load::Company, Box<dyn Error>> {
    if is_mops(t) {
        let code = equities::sources::mops::code(t.as_str());
        // The same issuer on EDGAR, through its US depositary shares.
        let cik = load::SAME_ISSUER_MOPS.iter().find(|(m, _)| *m == code)
            .and_then(|(_, us)| edgar.cik(us).ok()).map(|c| c as i64);
        return Ok(load::Company { ticker: t.as_str().to_string(), // An issuer EDGAR names too (TSMC, through TSM) keeps EDGAR's name.
            name: if cik.is_some() { None } else { taipei.get(&code).cloned() }, cik, edinet_code: None,
            mops_code: Some(code), exchange: Some("TWSE".to_string()), currency: "TWD".to_string() });
    }
    if is_edinet(t) {
        let last = edinet.reports(t.as_str())?.pop().ok_or("no EDINET reports")?;
        let code = last.edinet_code.clone();
        // The same issuer on EDGAR, through its US depositary shares.
        let cik = code.as_deref()
            .and_then(|c| load::SAME_ISSUER.iter().find(|(e, _)| *e == c))
            .and_then(|(_, us)| edgar.cik(us).ok())
            .map(|c| c as i64);
        Ok(load::Company { ticker: t.as_str().to_string(), name: last.filer_name.clone(), cik, edinet_code: code,
            mops_code: None, exchange: Some("TSE".to_string()), currency: "JPY".to_string() })
    } else {
        let cik = edgar.cik(t.as_str())?;
        let info = edgar.company(cik).ok();
        let exchange = info.as_ref().and_then(|i| {
            let at = i.tickers.iter().position(|x| x.eq_ignore_ascii_case(t.as_str()))?;
            i.exchanges.get(at).cloned().flatten()
        });
        let edinet_code = load::SAME_ISSUER.iter().find(|(_, us)| *us == t.as_str()).map(|(e, _)| e.to_string());
        let mops_code = load::SAME_ISSUER_MOPS.iter().find(|(_, us)| *us == t.as_str()).map(|(m, _)| m.to_string());
        Ok(load::Company { ticker: t.as_str().to_string(), name: info.map(|i| i.name), cik: Some(cik as i64),
            edinet_code, mops_code, exchange, currency: "USD".to_string() })
    }
}

/// One value per (ticker, item, period, currency, date): the last one read.
/// Filings are read oldest first, so a restatement replaces the original.
/// (For --dump --latest: Postgres keeps every version, with its filing.)
fn latest(items: Vec<equities::item::Reported>) -> Vec<equities::item::Reported> {
    let mut index = std::collections::HashMap::new();
    let mut out: Vec<equities::item::Reported> = Vec::with_capacity(items.len());
    for it in items {
        match index.entry((it.ticker, it.item, it.p, it.currency, it.date)) {
            std::collections::hash_map::Entry::Occupied(e) => out[*e.get()] = it,
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(out.len());
                out.push(it);
            }
        }
    }
    out
}

/// Every 10-Q and 10-K the company filed with EDGAR, oldest first, so a later
/// filing's restatement of an earlier period overwrites the original.
/// Every filing of a company the source has, read through `Statements`,
/// with what was left out reported.
fn read_company(equity: equities::Ticker, source: &str, company: load::sources::Company, reported_items: &mut Vec<equities::item::Reported>) {
    let (mut read, mut unread) = (0, 0);
    for mut filing in company.filings {
        let got = filing.read();
        let f = filing.filed();
        for note in &got.notes {
            eprintln!("{} {} {} ({}): {}", equity, f.form, f.period_end.map(|d| d.to_string()).unwrap_or_default(), f.accession, note);
        }
        // Nothing read and a reason why: a failure, not a report read.
        if got.items.is_empty() && !got.notes.is_empty() { unread += 1 } else { read += 1 }
        reported_items.extend(got.items);
    }
    for failure in &company.failures { eprintln!("failed to read {}", failure) }
    let mut also = Vec::new();
    if company.without_statements > 0 { also.push(format!("{} without statements to read", company.without_statements)) }
    if company.not_fetched > 0 { also.push(format!("{} not fetched yet", company.not_fetched)) }
    let failed = company.failures.len() + unread;
    if failed > 0 { also.push(format!("{} failed", failed)) }
    eprintln!("{}: read {} {} reports{}", equity, read, source,
        if also.is_empty() { String::new() } else { format!(", {}", also.join(", ")) });
}

fn read_edgar(cache: &edgar::Cache, equity: equities::Ticker, reported_items: &mut Vec<equities::item::Reported>) -> Result<(), Box<dyn Error>> {
    eprintln!("{}: CIK {}", equity, cache.cik(equity.as_str())?);
    read_company(equity, "EDGAR", load::sources::edgar(cache, equity)?, reported_items);
    Ok(())
}

/// "CIK38009": a filer with no ticker (a captive lender), by its CIK.
fn unlisted_cik(s: &str) -> Option<u64> {
    s.strip_prefix("CIK").or_else(|| s.strip_prefix("cik")).filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()
}

/// A Tokyo Stock Exchange ticker, read from EDINET.
fn is_edinet(t: equities::Ticker) -> bool {
    t.as_str().ends_with(".T")
}

fn is_mops(t: equities::Ticker) -> bool {
    t.as_str().ends_with(".TW")
}

fn read_mops(cache: &mops::Cache, equity: equities::Ticker, reported_items: &mut Vec<equities::item::Reported>) -> Result<(), Box<dyn Error>> {
    read_company(equity, "MOPS", load::sources::mops(cache, equity)?, reported_items);
    Ok(())
}

fn read_edinet(cache: &edinet::Cache, equity: equities::Ticker, reported_items: &mut Vec<equities::item::Reported>) -> Result<(), Box<dyn Error>> {
    read_company(equity, "EDINET", load::sources::edinet(cache, equity)?, reported_items);
    Ok(())
}

/// Print the series charted in Grafana, one row per (ticker, date), to check
/// the data before pushing it. Later reports restate earlier dates, so where a
/// (ticker, item, period, date) was reported more than once with different
/// values, the row is marked with '*'.
fn print_series(items: &[equities::item::Reported], cash_flow: bool) {
    use equities::item::Item;
    use equities::Period;
    use std::collections::BTreeMap;

    let cols: [(Item, Period, &str); 5] = if cash_flow { [
        (Item::NetCashProvidedByOperatingActivities, Period::ThreeMonths, "operating"),
        (Item::NetCashUsedInInvestingActivities, Period::ThreeMonths, "investing"),
        (Item::NetCashUsedInFinancingActivities, Period::ThreeMonths, "financing"),
        (Item::PurchasesRelatedToPropertyAndEquipmentAndIntangibleAssets, Period::ThreeMonths, "capex"),
        (Item::ChangeInCashAndCashEquivalents, Period::ThreeMonths, "chg cash"),
    ] } else { [
        (Item::Revenue, Period::ThreeMonths, "revenue"),
        (Item::NetIncome, Period::ThreeMonths, "net income"),
        (Item::CashAndCashEquivalents, Period::PointInTime, "cash"),
        (Item::MarketableSecurities, Period::PointInTime, "mkt sec"),
        (Item::Inventories, Period::PointInTime, "inventory"),
    ] };

    let mut table: BTreeMap<(String, chrono::NaiveDate), [Vec<f64>; 5]> = BTreeMap::new();
    for it in items {
        if let Some(i) = cols.iter().position(|(item, p, _)| *item == it.item && *p == it.p) {
            // Values in other currencies get their own rows, e.g. "TSM:TWD".
            let name = match it.currency {
                equities::Currency::USD => it.ticker.to_string(),
                c => format!("{}:{}", it.ticker, c),
            };
            let row = table.entry((name, it.date)).or_default();
            if !row[i].contains(&it.val) { row[i].push(it.val); }
        }
    }

    print!("{:<9}{:<12}", "ticker", "date");
    for (_, _, name) in &cols { print!("{:>12}", name); }
    println!();
    for ((ticker, date), row) in &table {
        print!("{:<9}{:<12}", ticker, date.to_string());
        for vals in row {
            let cell = match vals.as_slice() {
                [] => "-".to_string(),
                [v] => format!("{:.2}B", v / 1e9),
                vs => vs.iter().map(|v| format!("{:.2}", v / 1e9)).collect::<Vec<_>>().join("/"),
            };
            print!("{:>12}", cell);
        }
        println!();
    }
}

