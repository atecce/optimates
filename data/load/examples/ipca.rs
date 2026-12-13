//! The conditional factor model on our companies (lib's backtest::ipca):
//! each month, every company's characteristics (book, return on equity,
//! three years' earnings, cash flow and R&D to book, leverage, the cost of
//! equity, persistence, price-to-book, size, momentum, last month's return,
//! volatility) and its excess return over the next month (Stooq's
//! month-end total-return prices, less the three-month bill). Fitted with
//! K = 1…5 factors on an expanding window, refitted each January from 2017,
//! and judged out of sample as Kelly, Pruitt and Su judge it:
//!
//! - total R²: how much of each month's returns the model's loadings
//!   explain, with that month's factors (its cross-section, Γ fixed);
//! - predictive R²: with the factors' mean before it instead, a forecast.
//!
//!     load-valuation --export-features features.csv
//!     cargo run --release -p load --example ipca -- features.csv [--wide] [--dump PANEL.tsv]
//!
//! --wide adds 21: gross profitability, operating margin, accruals, asset and
//! sales growth, R&D and SG&A to sales, capex, cash, debt, inventory and
//! goodwill to assets, payout yield, stock pay and receivables to revenue,
//! the current ratio, interest coverage, share issuance (each as filed by the
//! month's end), six-month momentum, long-term reversal and dollar volume.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use backtest::ipca::{expected, factors_given, fit, rank_scale, Month};
use chrono::NaiveDate;
use postgres::{Client, NoTls};

const FEATURES: &[&str] = &["log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence", "log_pb"];

/// --wide's items and the period each is read in: a year's flows, stocks at a point.
const WIDE_ITEMS: &[(&str, &str)] = &[
    ("Revenue", "12m"), ("GrossProfit", "12m"), ("OperatingIncome", "12m"), ("NetIncome", "12m"),
    ("NetCashProvidedByOperatingActivities", "12m"), ("ResearchAndDevelopment", "12m"), ("SalesGeneralAndAdministrative", "12m"),
    ("PurchasesRelatedToPropertyAndEquipmentAndIntangibleAssets", "12m"), ("DividendsPaid", "12m"),
    ("PaymentsRelatedToRepurchasesOfCommonStock", "12m"), ("StockBasedCompensationExpense", "12m"), ("InterestExpense", "12m"),
    ("TotalAssets", "pit"), ("CashAndCashEquivalents", "pit"), ("TotalDebt", "pit"), ("AccountsReceivableNet", "pit"),
    ("Inventories", "pit"), ("TotalCurrentAssets", "pit"), ("TotalCurrentLiabilities", "pit"), ("SharesOutstanding", "pit"), ("Goodwill", "pit"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("features.csv")?;
    // Each company's inputs by month ("2016-12"): FEATURES, then size.
    let mut r = csv::Reader::from_path(&path)?;
    let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or(format!("no column {}", name));
    let (date, ticker, mv) = (col("date")?, col("ticker")?, col("market_value")?);
    let features: Vec<usize> = FEATURES.iter().map(|f| col(f)).collect::<Result<_, _>>()?;
    let mut inputs: BTreeMap<String, Vec<(String, Vec<f64>)>> = BTreeMap::new();
    for rec in r.records() {
        let rec = rec?;
        let num = |i: usize| rec[i].parse::<f64>().unwrap_or(f64::NAN);
        let mut x: Vec<f64> = features.iter().map(|i| num(*i)).collect();
        x.push(num(mv).ln());
        inputs.entry(rec[date][..7].to_string()).or_default().push((rec[ticker].to_string(), x));
    }
    // Month-end closes by ticker and month; the bill's monthly rate.
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let tickers: Vec<String> = { let mut t: Vec<String> = inputs.values().flatten().map(|(t, _)| t.clone()).collect(); t.sort(); t.dedup(); t };
    let mut closes: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
    for row in db.query("SELECT symbol, to_char(date, 'YYYY-MM'), close FROM stooq_month WHERE symbol = ANY($1) AND date >= '2009-01-01'", &[&tickers])? {
        closes.entry(row.get(0)).or_default().insert(row.get(1), row.get(2));
    }
    let bill: HashMap<String, f64> = db.query("SELECT to_char(date, 'YYYY-MM'), value FROM fred_observation WHERE series_id = 'TB3MS'", &[])?
        .iter().map(|r| (r.get::<_, String>(0), r.get::<_, f64>(1) / 1200.0)).collect();
    // --wide: the filings' items too, each as known at the month's end (filed
    // by then), and the month's dollar volume.
    let wide = std::env::args().any(|a| a == "--wide");
    let mut volumes: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
    let mut issuer: HashMap<String, i32> = HashMap::new();
    // (issuer, item) → (period end, filed, value), by period end.
    let mut facts: HashMap<(i32, String), Vec<(NaiveDate, NaiveDate, f64)>> = HashMap::new();
    if wide {
        for row in db.query("SELECT symbol, to_char(date, 'YYYY-MM'), close * volume FROM stooq_month WHERE symbol = ANY($1) AND date >= '2009-01-01' AND volume > 0", &[&tickers])? {
            volumes.entry(row.get(0)).or_default().insert(row.get(1), row.get(2));
        }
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
            // Each item in the period it's read in: flows a year's, stocks at a point.
            let want = WIDE_ITEMS.iter().find(|(i, _)| *i == item).map(|(_, p)| *p).unwrap_or("12m");
            if period != want { continue }
            facts.entry((id, item)).or_default().push((row.get(3), row.get(4), row.get(5)));
        }
        for v in facts.values_mut() { v.sort_by_key(|x| (x.0, x.1)) }
        eprintln!("--wide: {} issuers' items, {} series", ids.len(), facts.len());
    }
    let months_all: Vec<String> = inputs.keys().cloned().collect();
    let next_month = |m: &str| -> String {
        let (y, mo): (i32, u32) = (m[..4].parse().unwrap(), m[5..7].parse().unwrap());
        if mo == 12 { format!("{}-01", y + 1) } else { format!("{}-{:02}", y, mo + 1) }
    };
    let back = |m: &str, k: i32| -> String {
        let (y, mo): (i32, i32) = (m[..4].parse().unwrap(), m[5..7].parse().unwrap());
        let t = y * 12 + (mo - 1) - k;
        format!("{}-{:02}", t / 12, t % 12 + 1)
    };
    // The panel: each month's companies with a next-month return.
    let mut panel: Vec<(String, Month)> = Vec::new();
    for m in &months_all {
        let nm = next_month(m);
        let rf = bill.get(m).copied().unwrap_or(0.0);
        let (mut raw, mut ret) = (Vec::new(), Vec::new());
        for (t, x) in &inputs[m] {
            let Some(c) = closes.get(t) else { continue };
            let (Some(now), Some(next)) = (c.get(m), c.get(&nm)) else { continue };
            if *now <= 0.0 { continue }
            // Momentum (12 to 2 months back), last month's return, a year's volatility.
            let at = |k: i32| c.get(&back(m, k)).copied();
            let momentum = match (at(1), at(12)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN };
            let reversal = at(1).map(|p| now / p - 1.0).unwrap_or(f64::NAN);
            let rets: Vec<f64> = (0..12).filter_map(|k| Some(at(k)? / at(k + 1)? - 1.0)).collect();
            let vol = if rets.len() >= 10 { let mean = rets.iter().sum::<f64>() / rets.len() as f64; (rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (rets.len() - 1) as f64).sqrt() } else { f64::NAN };
            let mut row = x.clone();
            row.extend([momentum, reversal, vol]);
            if wide {
                let month_end = NaiveDate::parse_from_str(&format!("{}-01", nm), "%Y-%m-%d").unwrap().pred_opt().unwrap();
                let id = issuer.get(t).copied();
                // The latest value known by the month's end, and the one a year before it.
                let known = |item: &str| -> Option<(NaiveDate, f64)> {
                    facts.get(&(id?, item.to_string()))?.iter().rev().find(|(_, filed, _)| *filed <= month_end).map(|(pe, _, v)| (*pe, *v))
                };
                let prior = |item: &str| -> Option<f64> {
                    let (pe, _) = known(item)?;
                    facts.get(&(id?, item.to_string()))?.iter().rev()
                        .find(|(p, filed, _)| *filed <= month_end && (330..=400).contains(&(pe - *p).num_days())).map(|(_, _, v)| *v)
                };
                let v = |item: &str| known(item).map(|(_, v)| v);
                let ratio = |a: Option<f64>, b: Option<f64>| match (a, b) { (Some(a), Some(b)) if b.abs() > 0.0 => a / b, _ => f64::NAN };
                let growth = |item: &str| match (v(item), prior(item)) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN };
                let assets = v("TotalAssets");
                let market = x.last().map(|lnmv| lnmv.exp());
                let payout = match (v("DividendsPaid"), v("PaymentsRelatedToRepurchasesOfCommonStock"), market) {
                    (d, b, Some(m)) if m > 0.0 && (d.is_some() || b.is_some()) => (d.unwrap_or(0.0).abs() + b.unwrap_or(0.0).abs()) / m,
                    _ => f64::NAN,
                };
                let accruals = match (v("NetIncome"), v("NetCashProvidedByOperatingActivities"), assets) {
                    (Some(ni), Some(cfo), Some(a)) if a > 0.0 => (ni - cfo) / a, _ => f64::NAN,
                };
                let coverage = match (v("OperatingIncome"), v("InterestExpense")) { (Some(o), Some(i)) if i.abs() > 0.0 => (o / i.abs()).clamp(-50.0, 50.0), _ => f64::NAN };
                let at6 = at(6);
                let at13 = at(13);
                let at36 = at(36);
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
                    match (at(1), at6) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN },
                    match (at13, at36) { (Some(a), Some(b)) if b > 0.0 => a / b - 1.0, _ => f64::NAN },
                    volumes.get(t).and_then(|vm| vm.get(m)).map(|dv| dv.max(1.0).ln()).unwrap_or(f64::NAN),
                ]);
            }
            raw.push(row);
            ret.push(next / now - 1.0 - rf);
        }
        if raw.len() >= 50 { panel.push((m.clone(), Month { z: rank_scale(&raw), r: ret })) }
    }
    eprintln!("{} months, {} company-months, {} characteristics and a constant", panel.len(), panel.iter().map(|p| p.1.r.len()).sum::<usize>(), panel.first().map(|p| p.1.z[0].len() - 1).unwrap_or(0));
    // --dump FILE: the panel, a line per company-month ("month \t return \t z1 \t …"),
    // for the neural version (data/mlx's mlx-factors).
    if let Some(out) = std::env::args().skip_while(|a| a != "--dump").nth(1) {
        let mut s = String::new();
        for (m, month) in &panel {
            for (z, r) in month.z.iter().zip(&month.r) {
                s += &format!("{}\t{}\t{}\n", m, r, z.iter().map(|v| format!("{:.5}", v)).collect::<Vec<_>>().join("\t"));
            }
        }
        std::fs::write(&out, s)?;
        eprintln!("panel written to {}", out);
        return Ok(());
    }
    println!("{:>3} {:>16} {:>16}   (out of sample, {} to {})", "K", "total R²", "predictive R²",
             panel.iter().find(|p| p.0.as_str() >= "2017-01").map(|p| p.0.as_str()).unwrap_or("?"), panel.last().map(|p| p.0.as_str()).unwrap_or("?"));
    for k in 1..=5 {
        let (mut sse_total, mut sse_pred, mut sst) = (0.0, 0.0, 0.0);
        let mut fitted: Option<(String, Vec<Vec<f64>>, Vec<f64>)> = None;
        for (i, (m, month)) in panel.iter().enumerate() {
            if m.as_str() < "2017-01" { continue }
            // Refit each January (or first time) on every month before.
            let year = &m[..4];
            if fitted.as_ref().is_none_or(|(y, _, _)| y != year) {
                let train: Vec<Month> = panel[..i].iter().map(|p| p.1.clone()).collect();
                let Some(f) = fit(&train, k, 100) else { continue };
                let lambda: Vec<f64> = (0..k).map(|c| f.factors.iter().map(|x| x[c]).sum::<f64>() / f.factors.len() as f64).collect();
                fitted = Some((year.to_string(), f.gamma, lambda));
            }
            let (_, gamma, lambda) = fitted.as_ref().unwrap();
            // The month's own factors, Γ fixed: the total fit.
            let l = month.z[0].len();
            let mut zz = vec![vec![0.0; l]; l];
            let mut zr = vec![0.0; l];
            for (z, r) in month.z.iter().zip(&month.r) {
                for a in 0..l { zr[a] += z[a] * r; for b in 0..l { zz[a][b] += z[a] * z[b] } }
            }
            let Some(f) = factors_given(gamma, &zz, &zr) else { continue };
            for (z, r) in month.z.iter().zip(&month.r) {
                sse_total += (r - expected(gamma, z, &f)).powi(2);
                sse_pred += (r - expected(gamma, z, lambda)).powi(2);
                sst += r * r;
            }
        }
        println!("{:>3} {:>15.1}% {:>15.2}%", k, 100.0 * (1.0 - sse_total / sst), 100.0 * (1.0 - sse_pred / sst));
    }
    Ok(())
}
