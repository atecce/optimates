//! The conditional factor model on our companies (lib's backtest::ipca, on
//! load's factors panel): fitted with K = 1…5 factors on an expanding
//! window, refitted each January from 2017, and judged out of sample as
//! Kelly, Pruitt and Su judge it:
//!
//! - total R²: how much of each month's returns the model's loadings
//!   explain, with that month's factors (its cross-section, Γ fixed);
//! - predictive R²: with the factors' mean before it instead, a forecast.
//!
//!     load-valuation --export-features features.csv
//!     cargo run --release -p load --example ipca -- features.csv [--wide] [--fundamental] [--dump PANEL.tsv]
//!
//! --wide: 34 characteristics (load's factors::NAMES), else the first 13.
//! --fundamental: without the seven price-action ones (factors::PRICE_ACTION).
//! --price-only: only those seven. --constant-only: none, the market alone.

use std::error::Error;

use backtest::ipca::{expected, factors_given, fit, rank_scale, Month};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("features.csv")?;
    let wide = std::env::args().any(|a| a == "--wide");
    // --fundamental: without the price-action characteristics (load's factors::PRICE_ACTION).
    let fundamental = std::env::args().any(|a| a == "--fundamental");
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    // The months whose next returns are known, each company with one.
    let panel: Vec<(String, Month)> = load::factors::panel(&mut db, &path, wide)?.into_iter().filter_map(|pm| {
        let (raw, r): (Vec<Vec<f64>>, Vec<f64>) = pm.raw.into_iter().zip(pm.ret).filter_map(|(x, r)| Some((x, r?))).unzip();
        let raw = if fundamental { load::factors::fundamentals_only(&raw) } else { raw };
        // --price-only: just the price action; --constant-only: no characteristics, the market alone.
        let raw: Vec<Vec<f64>> = if std::env::args().any(|a| a == "--price-only") {
            let keep: Vec<usize> = (0..load::factors::NAMES.len()).filter(|l| load::factors::PRICE_ACTION.contains(&load::factors::NAMES[*l])).collect();
            raw.iter().map(|x| keep.iter().map(|l| x[*l]).collect()).collect()
        } else if std::env::args().any(|a| a == "--constant-only") {
            raw.iter().map(|_| Vec::new()).collect()
        } else { raw };
        (raw.len() >= 50).then(|| (pm.month, Month { z: rank_scale(&raw), r }))
    }).collect();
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
        let (total, predictive) = out_of_sample(&panel, k);
        println!("{:>3} {:>15.1}% {:>15.2}%", k, 100.0 * total, 100.0 * predictive);
    }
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
