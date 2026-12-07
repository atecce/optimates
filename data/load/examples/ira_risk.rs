//! The owner's IRA as one portfolio: its funds' monthly returns (Stooq's
//! prices, adjusted for splits and dividends) over ten years, their
//! covariance, and the whole's return, volatility and Sharpe ratio (over
//! T-bills, SHV) at today's weights, at equal weights and against VTI
//! alone; which funds carry its risk; how much diversification buys.
//! Holdings under $100 left out.
//!
//!     cargo run --release -p load --example ira_risk > ~/taxes/ira-risk.md
//!
//! The figures are the owner's: to a private file, never the repository.

use std::collections::BTreeMap;
use std::error::Error;

use backtest::portfolio::{annualized, figures, sharpe, Returns};
use chrono::NaiveDate;
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut held: BTreeMap<String, f64> = BTreeMap::new();
    for r in db.query(
        "SELECT coalesce(s.ticker, s.name), sum(h.quantity * h.price)
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND a.subtype = 'ira' AND coalesce(s.type, '') <> 'cash'
         GROUP BY 1 HAVING sum(h.quantity * h.price) >= 100", &[])? {
        held.insert(r.get(0), r.get(1));
    }
    let from = NaiveDate::from_ymd_opt(2016, 11, 1).unwrap();
    let mut closes: BTreeMap<String, Vec<(NaiveDate, f64)>> = BTreeMap::new();
    for r in db.query("SELECT upper(symbol), date, close FROM stooq_month WHERE date >= $1 AND close > 0 ORDER BY date", &[&from])? {
        let s: String = r.get(0);
        if held.contains_key(&s) || s == "SHV" || s == "VTI" { closes.entry(s).or_default().push((r.get(1), r.get(2))) }
    }
    // The months every fund with a full history has.
    let full = closes.values().map(|c| c.len()).max().unwrap_or(0);
    let returns = |c: &[(NaiveDate, f64)]| c.windows(2).map(|w| w[1].1 / w[0].1 - 1.0).collect::<Vec<f64>>();
    let names: Vec<String> = held.keys().filter(|t| closes.get(*t).is_some_and(|c| c.len() == full)).cloned().collect();
    let r: Vec<Vec<f64>> = names.iter().map(|t| returns(&closes[t])).collect();
    let ret = Returns(&r);
    let (means, cov) = (ret.means(), ret.covariance());
    let rf = closes.get("SHV").map(|c| { let x = returns(c); x.iter().sum::<f64>() / x.len() as f64 * 12.0 }).unwrap_or(0.0);
    let total: f64 = names.iter().map(|t| held[t]).sum();
    let today: Vec<f64> = names.iter().map(|t| held[t] / total).collect();
    let equal = vec![1.0 / names.len() as f64; names.len()];
    let first = closes.values().find(|c| c.len() == full).map(|c| c[0].0).unwrap();
    let last = closes.values().find(|c| c.len() == full).map(|c| c.last().unwrap().0).unwrap();

    println!("# The IRA as one portfolio\n");
    println!("{} funds of $100 or more with a full history ({} of {} held), ${:.0} of them; {} monthly returns, {} to {}; T-bills (SHV) {:.1}% a year.\n",
        names.len(), names.len(), held.len(), total, full - 1, first, last, rf * 100.0);
    println!("| Portfolio | Return % | Volatility % | Sharpe | Diversification |\n| --- | --- | --- | --- | --- |");
    for (label, w) in [("Today's weights", &today), ("Equal weights", &equal)] {
        let f = annualized(&figures(w, &means, &cov));
        println!("| {} | {:.1} | {:.1} | {:.2} | {:.2} |", label, f.mean * 100.0, f.volatility * 100.0, sharpe(&f, rf), f.diversification);
    }
    if let Some(c) = closes.get("VTI").filter(|c| c.len() == full) {
        let v = vec![returns(c)];
        let rv = Returns(&v);
        let f = annualized(&figures(&[1.0], &rv.means(), &rv.covariance()));
        println!("| VTI alone | {:.1} | {:.1} | {:.2} | 1.00 |", f.mean * 100.0, f.volatility * 100.0, sharpe(&f, rf));
    }
    let f = figures(&today, &means, &cov);
    let mut carried: Vec<(&String, f64, f64)> = names.iter().zip(&f.contributions).zip(&today).map(|((n, c), w)| (n, c / f.volatility, *w)).collect();
    carried.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("\n## Who carries the risk\n\nEach fund's share of the portfolio's volatility against its share of the money (today's weights).\n");
    println!("| Fund | Share of risk % | Share of money % |\n| --- | --- | --- |");
    for (n, c, w) in carried.iter().take(12) { println!("| {} | {:.1} | {:.1} |", n, c * 100.0, w * 100.0) }
    println!("| … | | |");
    for (n, c, w) in carried.iter().rev().take(5).collect::<Vec<_>>().into_iter().rev() { println!("| {} | {:.1} | {:.1} |", n, c * 100.0, w * 100.0) }
    let k = names.len();
    let corr = |i: usize, j: usize| cov[i][j] / (cov[i][i] * cov[j][j]).sqrt();
    let mut sum = 0.0;
    for i in 0..k { for j in (i + 1)..k { sum += corr(i, j) } }
    println!("\nThe average correlation between two of the funds: {:.2}. Funds without ten years of prices (left out): {}.",
        sum / (k * (k - 1) / 2) as f64, held.keys().filter(|t| !names.contains(t)).cloned().collect::<Vec<_>>().join(", "));
    Ok(())
}
