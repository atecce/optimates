//! The owner's accounts, the IRA and the individual (brokerage) one, each as
//! one portfolio, over five years of month-ends (Stooq, total returns): how
//! many independent bets its holdings make (the effective number, from the
//! eigenvalues), how much the largest holdings alone would have done, and
//! how few broad funds reproduce its returns (forward selection, least
//! squares). Holdings under $100, options, crypto and cash left out.
//!
//!     cargo run --release -p load --example consolidate > ~/taxes/consolidate.md
//!
//! The figures are the owner's: to a private file, never the repository.

use std::collections::BTreeMap;
use std::error::Error;

use backtest::portfolio::{annualized, correlation, effective_bets, figures, sharpe, Returns};
use chrono::NaiveDate;
use postgres::{Client, NoTls};

const MONTHS: usize = 60;
/// Broad funds a portfolio might be reproduced with.
const CANDIDATES: &[&str] = &["VTI", "VOO", "QQQ", "IWM", "VTV", "VUG", "SCHD", "VXUS", "VEA", "VWO", "BND", "TLT", "GLD",
                              "XLE", "XLF", "XLK", "XLV", "SMH"];

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    // The last MONTHS + 1 month-ends Stooq has.
    let dates: Vec<NaiveDate> = db.query("SELECT DISTINCT date FROM stooq_month WHERE upper(symbol) = 'SPY' ORDER BY date DESC LIMIT $1",
        &[&((MONTHS + 1) as i64)])?.iter().map(|r| r.get(0)).rev().collect();
    let mut closes: BTreeMap<String, BTreeMap<NaiveDate, f64>> = BTreeMap::new();
    for r in db.query("SELECT upper(symbol), date, close FROM stooq_month WHERE date = ANY($1) AND close > 0", &[&dates])? {
        closes.entry(r.get(0)).or_default().insert(r.get(1), r.get(2));
    }
    let returns_of = |t: &str| -> Option<Vec<f64>> {
        let c = closes.get(t)?;
        let v: Option<Vec<f64>> = dates.iter().map(|d| c.get(d).copied()).collect();
        let v = v?;
        Some(v.windows(2).map(|w| w[1] / w[0] - 1.0).collect())
    };
    let rf = returns_of("SHV").map(|r| r.iter().sum::<f64>() / r.len() as f64 * 12.0).unwrap_or(0.0);
    println!("# The accounts, consolidated\n");
    println!("{} monthly returns, {} to {}; T-bills (SHV) {:.1}% a year. Holdings of $100 or more; options, crypto and cash left out.\n",
        MONTHS, dates[0], dates.last().unwrap(), rf * 100.0);

    for (account, label) in [("ira", "The IRA"), ("brokerage", "The individual account")] {
        let mut held: BTreeMap<String, f64> = BTreeMap::new();
        for r in db.query(
            "SELECT upper(s.ticker), sum(h.quantity * h.price)
             FROM portfolio_holding h JOIN portfolio_account a USING (account_id) JOIN portfolio_security s USING (security_id)
             WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND a.subtype = $1 AND s.type IN ('equity', 'etf') AND s.ticker IS NOT NULL
             GROUP BY 1 HAVING sum(h.quantity * h.price) >= 100", &[&account])? {
            held.insert(r.get(0), r.get(1));
        }
        let total: f64 = held.values().sum();
        let names: Vec<String> = held.keys().filter(|t| returns_of(t).is_some()).cloned().collect();
        let covered: f64 = names.iter().map(|t| held[t]).sum();
        let r: Vec<Vec<f64>> = names.iter().map(|t| returns_of(t).unwrap()).collect();
        let ret = Returns(&r);
        let (means, cov) = (ret.means(), ret.covariance());
        let w: Vec<f64> = names.iter().map(|t| held[t] / covered).collect();
        let f = annualized(&figures(&w, &means, &cov));
        let corr = correlation(&cov);
        // Weighted: the covariance of each holding's contribution, so a
        // tiny holding counts for little.
        let weighted: Vec<Vec<f64>> = (0..names.len()).map(|i| (0..names.len()).map(|j| w[i] * w[j] * cov[i][j]).collect()).collect();
        let k = names.len();
        let mut sum = 0.0;
        for i in 0..k { for j in (i + 1)..k { sum += corr[i][j] } }
        let eig = backtest::portfolio::eigenvalues(&corr);

        println!("## {}\n", label);
        println!("{} holdings, ${:.0}; {} of them with five years of prices, {:.0}% of the money.\n", held.len(), total, k, covered / total * 100.0);
        println!("| | |\n|---|---|");
        println!("| Return, % a year | {:.1} |", f.mean * 100.0);
        println!("| Volatility, % | {:.1} |", f.volatility * 100.0);
        println!("| Sharpe | {:.2} |", sharpe(&f, rf));
        println!("| Diversification (own volatilities over the whole's) | {:.2} |", f.diversification);
        println!("| Average correlation between two holdings | {:.2} |", sum / (k * (k - 1) / 2).max(1) as f64);
        println!("| The first common factor's share of the holdings' variance | {:.0}% |", eig[0] / k as f64 * 100.0);
        println!("| Effective independent bets, holdings counted alike | {:.1} |", effective_bets(&corr));
        println!("| Effective independent bets, holdings weighted by money | {:.1} |", effective_bets(&weighted));
        if let Some(v) = returns_of("VTI") {
            let rows = vec![v];
            let vt = annualized(&figures(&[1.0], &Returns(&rows).means(), &Returns(&rows).covariance()));
            println!("| VTI alone: return, volatility, Sharpe | {:.1}%, {:.1}%, {:.2} |", vt.mean * 100.0, vt.volatility * 100.0, sharpe(&vt, rf));
        }

        // The largest holdings alone, reweighted to the whole.
        let mut by_size: Vec<usize> = (0..k).collect();
        by_size.sort_by(|a, b| w[*b].total_cmp(&w[*a]));
        println!("\nOnly the largest holdings, each kept at its weight among them:\n\n| Holdings | Share of the money % | Return % | Volatility % | Sharpe |\n|---|---|---|---|---|");
        for n in [1, 3, 5, 10, 20, 40, 80, k] {
            if n > k { continue }
            let top = &by_size[..n];
            let share: f64 = top.iter().map(|i| w[*i]).sum();
            let wt: Vec<f64> = (0..k).map(|i| if top.contains(&i) { w[i] / share } else { 0.0 }).collect();
            let g = annualized(&figures(&wt, &means, &cov));
            println!("| {} | {:.0} | {:.1} | {:.1} | {:.2} |", n, share * 100.0, g.mean * 100.0, g.volatility * 100.0, sharpe(&g, rf));
        }

        // How few broad funds reproduce the account's monthly returns.
        let port: Vec<f64> = (0..MONTHS).map(|t| (0..k).map(|i| w[i] * r[i][t]).sum()).collect();
        let cands: Vec<(&str, Vec<f64>)> = CANDIDATES.iter().filter_map(|c| returns_of(c).map(|v| (*c, v))).collect();
        let mean_y = port.iter().sum::<f64>() / MONTHS as f64;
        let total_ss: f64 = port.iter().map(|y| (y - mean_y).powi(2)).sum();
        let fit = |chosen: &[usize]| -> Option<(f64, f64, Vec<f64>)> {
            let x: Vec<Vec<f64>> = (0..MONTHS).map(|t| std::iter::once(1.0).chain(chosen.iter().map(|c| cands[*c].1[t])).collect()).collect();
            let b = stats::regression::least_squares(&x, &port, 1e-9)?.coefficients;
            let resid: Vec<f64> = (0..MONTHS).map(|t| port[t] - x[t].iter().zip(&b).map(|(a, c)| a * c).sum::<f64>()).collect();
            let ss: f64 = resid.iter().map(|e| e * e).sum();
            Some((1.0 - ss / total_ss, (ss / (MONTHS as f64 - chosen.len() as f64 - 1.0)).sqrt() * 12f64.sqrt(), b))
        };
        println!("\nHow few funds reproduce it: each step adds the fund that explains the most of what's left (least squares on monthly returns, with a constant).\n\n| Funds | Added | R² | Tracking error % a year | Weights |\n|---|---|---|---|---|");
        let mut chosen: Vec<usize> = Vec::new();
        for _ in 0..6 {
            let best = (0..cands.len()).filter(|c| !chosen.contains(c))
                .filter_map(|c| { let mut t = chosen.clone(); t.push(c); fit(&t).map(|f| (c, f)) })
                .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
            let Some((c, (r2, te, b))) = best else { break };
            chosen.push(c);
            let weights: Vec<String> = chosen.iter().zip(b.iter().skip(1)).map(|(i, x)| format!("{} {:.2}", cands[*i].0, x)).collect();
            println!("| {} | {} | {:.3} | {:.1} | {} |", chosen.len(), cands[c].0, r2, te * 100.0, weights.join(", "));
        }
        println!();
    }
    Ok(())
}
