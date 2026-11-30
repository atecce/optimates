//! The car makers with their lenders taken out (`equities::captive`): Ford
//! less Ford Credit, GM less GM Financial, each lender alone, and Tesla,
//! which has none, beside them. Year ends from the 10-Ks as first
//! reported (Postgres's `fact_first`); the lenders are issuers without a
//! listing, loaded with `store-equities CIK38009 CIK804269`.
//!
//!     cargo run --release -p store --example captives [-- R]     # R defaults to 0.09
//!
//! For each: ROE, assets per dollar of equity, debt per dollar of equity,
//! and residual income's persistence ω (next year's residual income on
//! this year's, both over this year's assets, as `persistence` fits it).

use std::collections::HashMap;
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use equities::captive::{Composed, Totals};
use postgres::{Client, NoTls};

/// A car maker by ticker, and its lender by CIK.
const PAIRS: [(&str, &str, i64, &str); 2] = [
    ("F", "Ford", 38009, "Ford Credit"),
    ("GM", "GM", 804269, "GM Financial"),
];

const ITEMS: [&str; 5] = ["TotalAssets", "TotalLiabilities", "StockholdersEquity", "TotalDebt", "NetIncome"];

fn main() -> Result<(), Box<dyn Error>> {
    let r: f64 = std::env::args().nth(1).map(|s| s.parse()).transpose()?.unwrap_or(0.09);
    let mut db = Client::connect(&store::default_url(), NoTls)?;
    let mut totals = |sql_where: &str, key: &(dyn postgres::types::ToSql + Sync)| -> Result<HashMap<i32, Totals>, Box<dyn Error>> {
        let items: Vec<String> = ITEMS.iter().map(|s| s.to_string()).collect();
        let rows = db.query(&format!(
            "SELECT f.item, f.period_end, f.value FROM fact_first f JOIN issuer i ON i.id = f.issuer_id
             WHERE {sql_where} AND f.item = ANY($2) AND NOT f.derived AND f.currency = 'USD'
               AND ((f.period = 'pit' AND f.item <> 'NetIncome') OR (f.period = '12m' AND f.item = 'NetIncome'))"),
            &[key, &items])?;
        let mut by: HashMap<(String, NaiveDate), f64> = HashMap::new();
        for row in rows {
            by.insert((row.get(0), row.get(1)), row.get(2));
        }
        Ok(year_ends(&by))
    };

        println!("r = {:.0}%; dollars in billions; ROE on equity at the year's start\n", r * 100.0);
    for (ticker, maker, cik, lender_name) in PAIRS {
        let consolidated = totals("i.id = (SELECT issuer_id FROM listing WHERE ticker = $1)", &ticker)?;
        let lender = totals("i.cik = $1", &cik)?;
        let mut years: Vec<i32> = consolidated.keys().copied().filter(|y| lender.contains_key(y)).collect();
        years.sort();
        let composed: Vec<(i32, Composed)> = years.iter().map(|y| (*y, Composed::split(consolidated[y], lender[y]))).collect();

        println!("{maker}: consolidated, without {lender_name}, and {lender_name} alone");
        println!("{:<5} | {:>7} {:>6} | {:>7} {:>6} {:>6} {:>6} | {:>7} {:>6} {:>6} | {:>6}",
            "year", "ROE", "A/E", "ROE", "A/E", "D/E", "assets", "ROE", "A/E", "D/E", "lender");
        println!("{:<5} | {:^14} | {:^28} | {:^21} | {:>6}", "", "consolidated", "automotive", "financial", "share");
        for w in composed.windows(2) {
            let ((_, p), (y, c)) = (&w[0], &w[1]);
            let whole = c.consolidated();
            let (prior_whole, a, f) = (p.consolidated(), &c.automotive, &c.financial);
            println!("{:<5} | {:>7} {:>6.1} | {:>7} {:>6.1} {:>6} {:>6.0} | {:>7} {:>6.1} {:>6} | {:>5.0}%",
                y, roe(&whole, &prior_whole), whole.leverage(),
                roe(a, &p.automotive), a.leverage(), ratio(a.debt_to_equity()), a.assets / 1e9,
                roe(f, &p.financial), f.leverage(), ratio(f.debt_to_equity()),
                100.0 * c.financial_share_of_assets());
        }
        let fit_of = |part: fn(&Composed) -> Totals| fit(&composed.iter().map(|(_, c)| part(c)).collect::<Vec<_>>(), r);
        println!("ω: consolidated {}, automotive {}, financial {}\n",
            show(fit_of(|c| c.consolidated())), show(fit_of(|c| c.automotive)), show(fit_of(|c| c.financial)));
    }

    // Toyota and Honda: their own splits by business (tm/mod.rs from the
    // 20-Fs, hmc/mod.rs from Honda's results summaries); in yen, so only
    // the ratios compare. Toyota is US GAAP to fiscal 2019, then IFRS (2020
    // restated: fiscal 2020's ROE divides IFRS earnings by US GAAP net
    // assets). Honda's earnings are before tax.
    let toyota: Vec<_> = equities::companies::tm::BY_BUSINESS_US_GAAP.iter().chain(&equities::companies::tm::BY_BUSINESS).collect();
    by_year("Toyota (fiscal years to March 31): non-financial services and Toyota Financial Services; US GAAP to 2019, IFRS from 2020", &toyota, r);
    let honda: Vec<_> = equities::companies::hmc::BY_BUSINESS.iter().collect();
    by_year("Honda (fiscal years to March 31): non-financial services and the finance subsidiaries; ROE before tax", &honda, r);

    let tesla = totals("i.id = (SELECT issuer_id FROM listing WHERE ticker = $1)", &"TSLA")?;
    let mut years: Vec<i32> = tesla.keys().copied().collect();
    years.sort();
    let tesla: Vec<Totals> = years.iter().map(|y| tesla[y]).collect();
    println!("Tesla, no lender: ω {}", show(fit(&tesla, r)));
    println!("{:<5} {:>7} {:>6} {:>6}", "year", "ROE", "A/E", "D/E");
    for (w, y) in tesla.windows(2).zip(&years[1..]) {
        println!("{:<5} {:>7} {:>6.1} {:>6}", y, roe(&w[1], &w[0]), w[1].leverage(), ratio(w[1].debt_to_equity()));
    }
    Ok(())
}

/// December year ends with every total but debt (debt only where
/// reported), by year.
fn year_ends(by: &HashMap<(String, NaiveDate), f64>) -> HashMap<i32, Totals> {
    let mut out = HashMap::new();
    let ends: Vec<NaiveDate> = by.keys().map(|k| k.1).filter(|d| d.month() == 12 && d.day() == 31).collect();
    for end in ends {
        let get = |item: &str| by.get(&(item.to_string(), end)).copied();
        let (Some(assets), Some(liabilities), Some(equity), Some(net_income)) =
            (get("TotalAssets"), get("TotalLiabilities"), get("StockholdersEquity"), get("NetIncome")) else { continue };
        out.insert(end.year(), Totals { assets, liabilities, equity, debt: get("TotalDebt"), net_income });
    }
    out
}

fn roe(t: &Totals, prior: &Totals) -> String {
    if prior.equity <= 0.0 { return String::new() }
    format!("{:.0}%", 100.0 * t.roe(prior))
}

fn ratio(x: Option<f64>) -> String {
    x.map(|x| format!("{:.1}", x)).unwrap_or_default()
}

/// ω: next year's residual income on this year's, both over this year's
/// assets, through the origin, with its standard error and the pairs used.
fn fit(years: &[Totals], r: f64) -> Option<(f64, f64, usize)> {
    let x: Vec<Option<f64>> = years.windows(2).map(|w| (w[0].equity > 0.0).then(|| w[1].net_income - r * w[0].equity)).collect();
    let pairs: Vec<(f64, f64)> = x.windows(2).zip(&years[1..]).filter_map(|(w, y)| {
        let (Some(now), Some(next)) = (w[0], w[1]) else { return None };
        Some((now / y.assets, next / y.assets))
    }).collect();
    let n = pairs.len();
    if n < 3 { return None }
    let sxx: f64 = pairs.iter().map(|p| p.0 * p.0).sum();
    if sxx == 0.0 { return None }
    let omega = pairs.iter().map(|p| p.0 * p.1).sum::<f64>() / sxx;
    let sse: f64 = pairs.iter().map(|p| (p.1 - omega * p.0).powi(2)).sum();
    Some((omega, (sse / (n - 1) as f64 / sxx).sqrt(), n))
}

fn show(f: Option<(f64, f64, usize)>) -> String {
    f.map(|(o, se, n)| format!("{:.2} ± {:.2} ({} years)", o, se, n)).unwrap_or_else(|| "too few years".to_string())
}

/// A car maker that splits itself (`captive::YearByBusiness`), year by
/// year, with its parts' persistence.
fn by_year(title: &str, years: &[&equities::captive::YearByBusiness], r: f64) {
    let rows: Vec<(i32, Composed)> = years.iter().map(|y| (y.year_end.year(), y.composed())).collect();
    println!("{title}");
    println!("{:<5} | {:>7} {:>6} | {:>7} {:>6} {:>6} | {:>7} {:>6} {:>6} | {:>6}",
        "year", "ROE", "A/E", "ROE", "A/E", "D/E", "ROE", "A/E", "D/E", "lender");
    for w in rows.windows(2) {
        let ((_, p), (y, c)) = (&w[0], &w[1]);
        let (whole, a, f) = (c.consolidated(), &c.automotive, &c.financial);
        println!("{:<5} | {:>7} {:>6.1} | {:>7} {:>6.1} {:>6} | {:>7} {:>6.1} {:>6} | {:>5.0}%",
            y, roe(&whole, &p.consolidated()), whole.leverage(),
            roe(a, &p.automotive), a.leverage(), ratio(a.debt_to_equity()),
            roe(f, &p.financial), f.leverage(), ratio(f.debt_to_equity()), 100.0 * c.financial_share_of_assets());
    }
    let fit_part = |part: fn(&Composed) -> Totals| fit(&rows.iter().map(|(_, c)| part(c)).collect::<Vec<_>>(), r);
    println!("ω: consolidated {}, automotive {}, financial {}\n",
        show(fit_part(|c| c.consolidated())), show(fit_part(|c| c.automotive)), show(fit_part(|c| c.financial)));
}
