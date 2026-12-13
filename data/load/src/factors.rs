//! The conditional factor model's panel (lib's backtest::ipca): each month,
//! every company's characteristics as known at the month's end and its
//! excess return over the next month, where that's known. The valuation
//! inputs (load-valuation --export-features), size, momentum, last month's
//! return and volatility from Stooq's month-end total-return closes, and
//! (wide) 21 more: the filings' items as filed by the month's end, six-month
//! momentum, long-term reversal and dollar volume. Read by load-factors
//! (each company's expected return, written for the dashboards) and by
//! examples/ipca (the out-of-sample test).

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use chrono::NaiveDate;
use postgres::Client;

/// The valuation inputs read from load-valuation's export.
const FEATURES: &[&str] = &["log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence", "log_pb"];

/// The characteristics' names, in the panel's column order (the narrow 13,
/// then the wide 21), for the app to show.
pub const NAMES: [&str; 34] = [
    "book value", "return on equity", "three years' earnings to book", "cash flow to book", "leverage", "R&D to book",
    "cost of equity", "persistence of returns on equity", "price-to-book", "size", "momentum (12 to 2 months)",
    "last month's return", "volatility",
    "gross profitability", "operating margin", "accruals", "asset growth", "sales growth", "R&D to sales", "SG&A to sales",
    "capex to assets", "cash to assets", "debt to assets", "payout yield", "stock pay to revenue", "receivables to revenue",
    "inventory to assets", "current ratio", "share issuance", "goodwill to assets", "interest coverage",
    "six-month momentum", "long-term reversal", "dollar volume",
];

/// The characteristics read from the stock's own trading, not the filings:
/// what the literature calls past returns (momentum, reversal) and trading
/// frictions (size, volatility, volume).
pub const PRICE_ACTION: [&str; 7] = [
    "size", "momentum (12 to 2 months)", "last month's return", "volatility",
    "six-month momentum", "long-term reversal", "dollar volume",
];

/// Panel rows (NAMES' order) without the price-action columns.
pub fn fundamentals_only(raw: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let keep: Vec<usize> = (0..NAMES.len()).filter(|l| !PRICE_ACTION.contains(&NAMES[*l])).collect();
    raw.iter().map(|x| keep.iter().filter_map(|l| x.get(*l).copied()).collect()).collect()
}

/// The wide items and the period each is read in: a year's flows, stocks at a point.
const WIDE_ITEMS: &[(&str, &str)] = &[
    ("Revenue", "12m"), ("GrossProfit", "12m"), ("OperatingIncome", "12m"), ("NetIncome", "12m"),
    ("NetCashProvidedByOperatingActivities", "12m"), ("ResearchAndDevelopment", "12m"), ("SalesGeneralAndAdministrative", "12m"),
    ("PurchasesRelatedToPropertyAndEquipmentAndIntangibleAssets", "12m"), ("DividendsPaid", "12m"),
    ("PaymentsRelatedToRepurchasesOfCommonStock", "12m"), ("StockBasedCompensationExpense", "12m"), ("InterestExpense", "12m"),
    ("TotalAssets", "pit"), ("CashAndCashEquivalents", "pit"), ("TotalDebt", "pit"), ("AccountsReceivableNet", "pit"),
    ("Inventories", "pit"), ("TotalCurrentAssets", "pit"), ("TotalCurrentLiabilities", "pit"), ("SharesOutstanding", "pit"), ("Goodwill", "pit"),
];

/// One month of the panel: its companies, their raw characteristics (NaN
/// where unknown; rank_scale them for the model), and their excess return
/// over the next month, where that's known yet.
pub struct PanelMonth {
    /// "2026-11"
    pub month: String,
    pub tickers: Vec<String>,
    pub raw: Vec<Vec<f64>>,
    pub ret: Vec<Option<f64>>,
}

fn next_month(m: &str) -> String {
    let (y, mo): (i32, u32) = (m[..4].parse().unwrap(), m[5..7].parse().unwrap());
    if mo == 12 { format!("{}-01", y + 1) } else { format!("{}-{:02}", y, mo + 1) }
}

fn back(m: &str, k: i32) -> String {
    let (y, mo): (i32, i32) = (m[..4].parse().unwrap(), m[5..7].parse().unwrap());
    let t = y * 12 + (mo - 1) - k;
    format!("{}-{:02}", t / 12, t % 12 + 1)
}

/// The last day of a month ("2026-11").
pub fn month_end(m: &str) -> NaiveDate {
    NaiveDate::parse_from_str(&format!("{}-01", next_month(m)), "%Y-%m-%d").unwrap().pred_opt().unwrap()
}

/// The panel from load-valuation's export (`features`) and the store.
pub fn panel(db: &mut Client, features: &str, wide: bool) -> Result<Vec<PanelMonth>, Box<dyn Error>> {
    let mut r = csv::Reader::from_path(features)?;
    let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or(format!("no column {}", name));
    let (date, ticker, mv) = (col("date")?, col("ticker")?, col("market_value")?);
    let cols: Vec<usize> = FEATURES.iter().map(|f| col(f)).collect::<Result<_, _>>()?;
    let mut inputs: BTreeMap<String, Vec<(String, Vec<f64>)>> = BTreeMap::new();
    for rec in r.records() {
        let rec = rec?;
        let num = |i: usize| rec[i].parse::<f64>().unwrap_or(f64::NAN);
        let mut x: Vec<f64> = cols.iter().map(|i| num(*i)).collect();
        x.push(num(mv).ln());
        inputs.entry(rec[date][..7].to_string()).or_default().push((rec[ticker].to_string(), x));
    }
    let tickers: Vec<String> = { let mut t: Vec<String> = inputs.values().flatten().map(|(t, _)| t.clone()).collect(); t.sort(); t.dedup(); t };
    let mut closes: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
    let mut volumes: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
    for row in db.query("SELECT symbol, to_char(date, 'YYYY-MM'), close, close * coalesce(volume, 0) FROM stooq_month WHERE symbol = ANY($1) AND date >= '2009-01-01'", &[&tickers])? {
        let (s, m): (String, String) = (row.get(0), row.get(1));
        closes.entry(s.clone()).or_default().insert(m.clone(), row.get(2));
        let dv: f64 = row.get(3);
        if dv > 0.0 { volumes.entry(s).or_default().insert(m, dv); }
    }
    let bill: HashMap<String, f64> = db.query("SELECT to_char(date, 'YYYY-MM'), value FROM fred_observation WHERE series_id = 'TB3MS'", &[])?
        .iter().map(|r| (r.get::<_, String>(0), r.get::<_, f64>(1) / 1200.0)).collect();
    let mut issuer: HashMap<String, i32> = HashMap::new();
    // (issuer, item) → (period end, filed, value), by period end.
    let mut facts: HashMap<(i32, String), Vec<(NaiveDate, NaiveDate, f64)>> = HashMap::new();
    if wide {
        for row in db.query("SELECT ticker, issuer_id FROM listing WHERE ticker = ANY($1)", &[&tickers])? {
            issuer.insert(row.get(0), row.get(1));
        }
        let ids: Vec<i32> = { let mut v: Vec<i32> = issuer.values().copied().collect(); v.sort(); v.dedup(); v };
        let items: Vec<String> = WIDE_ITEMS.iter().map(|(i, _)| i.to_string()).collect();
        for row in db.query(
            "SELECT DISTINCT ON (f.issuer_id, f.item, f.period_end, fi.filed_at) f.issuer_id, f.item, f.period, f.period_end, fi.filed_at, f.value
             FROM fact f JOIN filing fi USING (accession)
             WHERE f.issuer_id = ANY($1) AND f.item = ANY($2) AND f.period IN ('12m', 'pit') AND f.currency = 'USD'", &[&ids, &items])? {
            let (id, item, period): (i32, String, String) = (row.get(0), row.get(1), row.get(2));
            let want = WIDE_ITEMS.iter().find(|(i, _)| *i == item).map(|(_, p)| *p).unwrap_or("12m");
            if period != want { continue }
            facts.entry((id, item)).or_default().push((row.get(3), row.get(4), row.get(5)));
        }
        for v in facts.values_mut() { v.sort_by_key(|x| (x.0, x.1)) }
    }
    let mut out = Vec::new();
    for (m, companies) in &inputs {
        let nm = next_month(m);
        let rf = bill.get(m).copied().unwrap_or(0.0);
        let end = month_end(m);
        let mut pm = PanelMonth { month: m.clone(), tickers: Vec::new(), raw: Vec::new(), ret: Vec::new() };
        for (t, x) in companies {
            let Some(c) = closes.get(t) else { continue };
            let Some(now) = c.get(m).copied().filter(|p| *p > 0.0) else { continue };
            let at = |k: i32| c.get(&back(m, k)).copied();
            let momentum = match (at(1), at(12)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN };
            let reversal = at(1).map(|p| now / p - 1.0).unwrap_or(f64::NAN);
            let rets: Vec<f64> = (0..12).filter_map(|k| Some(at(k)? / at(k + 1)? - 1.0)).collect();
            let vol = if rets.len() >= 10 { let mean = rets.iter().sum::<f64>() / rets.len() as f64; (rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (rets.len() - 1) as f64).sqrt() } else { f64::NAN };
            let mut row = x.clone();
            row.extend([momentum, reversal, vol]);
            if wide {
                let id = issuer.get(t).copied();
                let known = |item: &str| -> Option<(NaiveDate, f64)> {
                    facts.get(&(id?, item.to_string()))?.iter().rev().find(|(_, filed, _)| *filed <= end).map(|(pe, _, v)| (*pe, *v))
                };
                let prior = |item: &str| -> Option<f64> {
                    let (pe, _) = known(item)?;
                    facts.get(&(id?, item.to_string()))?.iter().rev()
                        .find(|(p, filed, _)| *filed <= end && (330..=400).contains(&(pe - *p).num_days())).map(|(_, _, v)| *v)
                };
                let v = |item: &str| known(item).map(|(_, v)| v);
                let ratio = |a: Option<f64>, b: Option<f64>| match (a, b) { (Some(a), Some(b)) if b.abs() > 0.0 => a / b, _ => f64::NAN };
                let growth = |item: &str| match (v(item), prior(item)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN };
                let assets = v("TotalAssets");
                let market = x.last().map(|lnmv| lnmv.exp());
                let payout = match (v("DividendsPaid"), v("PaymentsRelatedToRepurchasesOfCommonStock"), market) {
                    (d, b, Some(mk)) if mk > 0.0 && (d.is_some() || b.is_some()) => (d.unwrap_or(0.0).abs() + b.unwrap_or(0.0).abs()) / mk,
                    _ => f64::NAN,
                };
                let accruals = match (v("NetIncome"), v("NetCashProvidedByOperatingActivities"), assets) {
                    (Some(ni), Some(cfo), Some(a)) if a > 0.0 => (ni - cfo) / a, _ => f64::NAN,
                };
                let coverage = match (v("OperatingIncome"), v("InterestExpense")) { (Some(o), Some(i)) if i.abs() > 0.0 => (o / i.abs()).clamp(-50.0, 50.0), _ => f64::NAN };
                row.extend([
                    ratio(v("GrossProfit"), assets),
                    ratio(v("OperatingIncome"), v("Revenue")),
                    accruals,
                    growth("TotalAssets"),
                    growth("Revenue"),
                    ratio(v("ResearchAndDevelopment"), v("Revenue")),
                    ratio(v("SalesGeneralAndAdministrative"), v("Revenue")),
                    ratio(v("PurchasesRelatedToPropertyAndEquipmentAndIntangibleAssets").map(f64::abs), assets),
                    ratio(v("CashAndCashEquivalents"), assets),
                    ratio(v("TotalDebt"), assets),
                    payout,
                    ratio(v("StockBasedCompensationExpense"), v("Revenue")),
                    ratio(v("AccountsReceivableNet"), v("Revenue")),
                    ratio(v("Inventories"), assets),
                    ratio(v("TotalCurrentAssets"), v("TotalCurrentLiabilities")),
                    growth("SharesOutstanding"),
                    ratio(v("Goodwill"), assets),
                    coverage,
                    match (at(1), at(6)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN },
                    match (at(13), at(36)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN },
                    volumes.get(t).and_then(|vm| vm.get(m)).map(|dv| dv.max(1.0).ln()).unwrap_or(f64::NAN),
                ]);
            }
            pm.tickers.push(t.clone());
            pm.raw.push(row);
            pm.ret.push(c.get(&nm).map(|next| next / now - 1.0 - rf));
        }
        if pm.raw.len() >= 50 { out.push(pm) }
    }
    Ok(out)
}
