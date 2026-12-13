//! The conditional factor model for the dashboards (lib's backtest::ipca,
//! load's factors panel, its 27 fundamentals: the seven price-action
//! characteristics left out, as they add nothing out of sample): fitted with three factors on
//! every month whose next returns are known; each company in the latest
//! month scored, its expected excess return for the next month (its
//! loadings, z'Γ, times the factors' mean) and each characteristic's part
//! in it (z_l (Γλ)_l: its rank times what the model pays for it); and the
//! model's out-of-sample record (refitted each January from 2017), beside
//! the market alone's (no characteristics: what the characteristics add is
//! the difference). Written
//! to factor_model, factor_expectation and factor_contribution, once per
//! month (a month already written is left).
//!
//!     load-valuation --export-features features.csv
//!     load-factors features.csv

use std::error::Error;

use backtest::ipca::{expected, factors_given, fit, rank_scale, Month};
use load::factors::{fundamentals_only, month_end, panel, NAMES, PRICE_ACTION};
use postgres::{Client, NoTls};

const FACTORS: usize = 3;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("usage: load-factors features.csv")?;
    let mut store = load::Store::connect(&load::default_url())?;
    for m in store.migrate()? { eprintln!("applied {}", m) }
    drop(store);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    // Only months that have ended: a month part-way through is scored once it's over.
    let today = chrono::Local::now().date_naive();
    let months: Vec<_> = panel(&mut db, &path, true)?.into_iter().filter(|pm| month_end(&pm.month) < today)
        .map(|mut pm| { pm.raw = fundamentals_only(&pm.raw); pm }).collect();
    let names: Vec<&str> = NAMES.iter().copied().filter(|n| !PRICE_ACTION.contains(n)).collect();
    let Some(latest) = months.last() else { return Err("no months".into()) };
    let scored = month_end(&latest.month);
    if db.query_opt("SELECT 1 FROM factor_model WHERE month = $1", &[&scored])?.is_some() {
        eprintln!("{} already written", scored);
        return Ok(());
    }
    // The months with next returns, for fitting.
    let train: Vec<(String, Month)> = months.iter().filter_map(|pm| {
        let (raw, r): (Vec<Vec<f64>>, Vec<f64>) = pm.raw.iter().zip(&pm.ret).filter_map(|(x, r)| Some((x.clone(), (*r)?))).unzip();
        (raw.len() >= 50).then(|| (pm.month.clone(), Month { z: rank_scale(&raw), r }))
    }).collect();
    let all: Vec<Month> = train.iter().map(|t| t.1.clone()).collect();
    let model = fit(&all, FACTORS, 100).ok_or("the model didn't fit")?;
    let lambda: Vec<f64> = (0..FACTORS).map(|c| model.factors.iter().map(|f| f[c]).sum::<f64>() / model.factors.len() as f64).collect();
    // What the model pays for each characteristic: Γλ.
    let price: Vec<f64> = model.gamma.iter().map(|row| row.iter().zip(&lambda).map(|(g, l)| g * l).sum()).collect();
    let (total, predictive) = out_of_sample(&train, FACTORS);
    // The market alone: no characteristics, one factor, the constant.
    let bare: Vec<(String, Month)> = train.iter().map(|(m, t)| (m.clone(), Month { z: t.z.iter().map(|z| vec![*z.last().unwrap_or(&1.0)]).collect(), r: t.r.clone() })).collect();
    let (_, market_alone) = out_of_sample(&bare, 1);
    // The latest month, every company with characteristics, scored.
    let z = rank_scale(&latest.raw);
    let mut tx = db.transaction()?;
    tx.execute("INSERT INTO factor_model (month, factors, months, companies, total_r2, predictive_r2, market_r2, characteristics) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
               &[&scored, &(FACTORS as i32), &(all.len() as i32), &(latest.tickers.len() as i32), &total, &predictive, &market_alone, &(names.len() as i32)])?;
    for (ticker, zi) in latest.tickers.iter().zip(&z) {
        tx.execute("INSERT INTO factor_expectation (month, ticker, expected) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
                   &[&scored, ticker, &expected(&model.gamma, zi, &lambda)])?;
        for (l, (v, p)) in zi.iter().zip(&price).enumerate() {
            let name = names.get(l).copied().unwrap_or("the market");
            tx.execute("INSERT INTO factor_contribution (month, ticker, characteristic, rank, contribution) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
                       &[&scored, ticker, &name, v, &(v * p)])?;
        }
    }
    tx.commit()?;
    eprintln!("{}: {} companies scored by {} factors fitted on {} months; out of sample, total R² {:.1}%, predictive {:.2}% (the market alone {:.2}%)",
              scored, latest.tickers.len(), FACTORS, all.len(), 100.0 * total, 100.0 * predictive, 100.0 * market_alone);
    Ok(())
}

/// Total and predictive R² from 2017, refitted each January on every month before.
fn out_of_sample(panel: &[(String, Month)], k: usize) -> (f64, f64) {
    let (mut sse_total, mut sse_pred, mut sst) = (0.0, 0.0, 0.0);
    let mut fitted: Option<(String, Vec<Vec<f64>>, Vec<f64>)> = None;
    for (i, (m, month)) in panel.iter().enumerate() {
        if m.as_str() < "2017-01" { continue }
        let year = &m[..4];
        if fitted.as_ref().is_none_or(|(y, _, _)| y != year) {
            let train: Vec<Month> = panel[..i].iter().map(|p| p.1.clone()).collect();
            let Some(f) = fit(&train, k, 100) else { continue };
            let lambda: Vec<f64> = (0..k).map(|c| f.factors.iter().map(|x| x[c]).sum::<f64>() / f.factors.len() as f64).collect();
            fitted = Some((year.to_string(), f.gamma, lambda));
        }
        let (_, gamma, lambda) = fitted.as_ref().unwrap();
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
    (1.0 - sse_total / sst, 1.0 - sse_pred / sst)
}
