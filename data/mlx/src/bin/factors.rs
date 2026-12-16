//! The conditional autoencoder (Gu, Kelly and Xiu, "Autoencoder Asset
//! Pricing Models", Journal of Econometrics, 2021), trained by Apple's MLX:
//! each company's factor loadings are a network of its characteristics
//! (β = net(z), z ranked to [−½, ½] with a constant), and the month's
//! factors a linear map of the characteristic-managed portfolios
//! (f = W Z'r / N); next month's excess return is β·f. IPCA (lib's
//! backtest::ipca, examples/ipca) is the same model with β linear in z.
//!
//! One test year per process (MLX 0.21 fails after many trainings in one
//! process on this Mac): trained on every month before the year, judged on
//! its months as Kelly, Pruitt and Su judge IPCA, the sums printed for a
//! script to add up:
//!
//! - total: β·f with the month's own portfolios;
//! - predictive: β·λ, λ the mean of the training months' factors.
//!
//!     cargo run --release -p load --example ipca -- features.csv --dump panel.tsv
//!     mlx-factors panel.tsv --year 2017 --k 3 [--cpu]

use std::collections::BTreeMap;
use std::error::Error;

use mlx_rs::error::Exception;
use mlx_rs::losses::MseLoss;
use mlx_rs::macros::ModuleParameters;
use mlx_rs::module::{Module, ModuleParameters as _};
use mlx_rs::nn::{self, Linear, Relu, Sequential};
use mlx_rs::optimizers::{Adam, Optimizer};
use mlx_rs::Array;

#[derive(Debug, ModuleParameters)]
struct Autoencoder {
    /// Characteristics to loadings: L → 32 → K.
    #[param]
    beta: Sequential,
    /// The managed portfolios to the factors: L → K.
    #[param]
    factor: Linear,
}

struct Month { z: Vec<f32>, r: Vec<f32>, n: i32 }

impl Month {
    fn arrays(&self, l: i32) -> (Array, Array) {
        (Array::from_slice(&self.z, &[self.n, l]), Array::from_slice(&self.r, &[self.n, 1]))
    }
}

/// The month's managed portfolios: Z'r / N, as a row.
fn portfolios(z: &Array, r: &Array, n: i32) -> Result<Array, Exception> {
    z.t().matmul(r)?.divide(&Array::from_float(n as f32))?.t().reshape(&[1, -1])
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let year = flag("--year").ok_or("--year")?;
    let k: i32 = flag("--k").map(|v| v.parse()).transpose()?.unwrap_or(3);
    if args.iter().any(|a| a == "--cpu") { mlx_rs::Device::set_default(&mlx_rs::Device::cpu()) }
    // The panel, by month.
    let mut by: BTreeMap<String, (Vec<f32>, Vec<f32>)> = BTreeMap::new();
    let mut l = 0usize;
    for line in std::fs::read_to_string(&args[0])?.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 { continue }
        let e = by.entry(f[0].to_string()).or_default();
        e.1.push(f[1].parse()?);
        let z: Vec<f32> = f[2..].iter().map(|v| v.parse().unwrap_or(0.0)).collect();
        l = z.len();
        e.0.extend(z);
    }
    let months: Vec<(String, Month)> = by.into_iter().map(|(m, (z, r))| { let n = r.len() as i32; (m, Month { z, r, n }) }).collect();
    let train: Vec<&Month> = months.iter().filter(|(m, _)| m.as_str() < format!("{}-01", year).as_str()).map(|(_, x)| x).collect();
    let test: Vec<&Month> = months.iter().filter(|(m, _)| m.starts_with(&year)).map(|(_, x)| x).collect();
    if train.len() < 24 || test.is_empty() { return Err("too few months".into()) }
    let li = l as i32;

    // Early stopping: the last 24 training months held out, the epochs that
    // forecast them best chosen; then an ensemble of three trained that long
    // on every training month, their forecasts averaged (Gu, Kelly and Xiu
    // regularize so).
    let (fit_on, held) = train.split_at(train.len() - 24);
    let (_, by_epoch) = train_model(fit_on, li, k, 30, Some(held))?;
    let best = by_epoch.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|(e, _)| e + 1).unwrap_or(10);
    let mut totals: Vec<Vec<f32>> = Vec::new();
    let mut preds: Vec<Vec<f32>> = Vec::new();
    for _ in 0..3 {
        let (mut model, _) = train_model(&train, li, k, best, None)?;
        let (t, p) = forecast(&mut model, &train, &test, li, k)?;
        if totals.is_empty() { totals = t; preds = p } else {
            for (a, b) in totals.iter_mut().zip(t) { for (x, y) in a.iter_mut().zip(b) { *x += y } }
            for (a, b) in preds.iter_mut().zip(p) { for (x, y) in a.iter_mut().zip(b) { *x += y } }
        }
    }
    let (mut sse_total, mut sse_pred, mut sst) = (0.0f64, 0.0f64, 0.0f64);
    for ((month, t), p) in test.iter().zip(&totals).zip(&preds) {
        for ((t, p), y) in t.iter().zip(p).zip(&month.r) {
            sse_total += ((y - t / 3.0) as f64).powi(2);
            sse_pred += ((y - p / 3.0) as f64).powi(2);
            sst += (*y as f64).powi(2);
        }
    }
    println!("SUM\t{}\t{}\t{}\t{}\t{}\t{}", k, year, sse_total, sse_pred, sst, best);
    Ok(())
}

/// A model trained `epochs` epochs over `months` (a fixed stride order each
/// epoch, every step evaluated); with `held`, its forecasting error there
/// after each epoch.
fn train_model(months: &[&Month], li: i32, k: i32, epochs: usize, held: Option<&[&Month]>) -> Result<(Autoencoder, Vec<f64>), Exception> {
    let mut model = Autoencoder {
        beta: Sequential::new().append(Linear::new(li, 32)?).append(Relu).append(Linear::new(32, k)?),
        factor: Linear::new(li, k)?,
    };
    let mut optimizer = Adam::new(1e-3);
    let loss = |m: &mut Autoencoder, (z, r, x): (&Array, &Array, &Array)| -> Result<Array, Exception> {
        let beta = m.beta.forward(z)?;
        let f = m.factor.forward(x)?;
        MseLoss::new().apply(&beta.matmul(&f.t())?, r)
    };
    let mut step = nn::value_and_grad(loss);
    let mut by_epoch = Vec::new();
    let n = months.len();
    for epoch in 0..epochs {
        for i in 0..n {
            let month = months[(i * 7 + epoch * 13) % n];
            let (z, r) = month.arrays(li);
            let x = portfolios(&z, &r, month.n)?;
            let (value, grads) = step(&mut model, (&z, &r, &x))?;
            optimizer.update(&mut model, grads)?;
            value.eval()?;
            for (_, p) in model.parameters().flatten() { let p: &Array = p; p.eval()?; }
        }
        if let Some(held) = held {
            let (_, p) = forecast(&mut model, months, held, li, k)?;
            let sse: f64 = held.iter().zip(&p).map(|(m, p)| m.r.iter().zip(p).map(|(y, q)| ((y - q) as f64).powi(2)).sum::<f64>()).sum();
            by_epoch.push(sse);
        }
    }
    Ok((model, by_epoch))
}

/// Each test month's returns as the model has them: with the month's own
/// factors (total), and with the training months' mean factors (forecast).
fn forecast(model: &mut Autoencoder, train: &[&Month], test: &[&Month], li: i32, k: i32) -> Result<(Vec<Vec<f32>>, Vec<Vec<f32>>), Exception> {
    let mut lambda = vec![0.0f32; k as usize];
    for month in train {
        let (z, r) = month.arrays(li);
        let f = model.factor.forward(&portfolios(&z, &r, month.n)?)?;
        f.eval()?;
        for (a, b) in lambda.iter_mut().zip(f.as_slice::<f32>()) { *a += b / train.len() as f32 }
    }
    let lambda = Array::from_slice(&lambda, &[1, k]);
    let (mut totals, mut preds) = (Vec::new(), Vec::new());
    for month in test {
        let (z, r) = month.arrays(li);
        let beta = model.beta.forward(&z)?;
        let f = model.factor.forward(&portfolios(&z, &r, month.n)?)?;
        let total = beta.matmul(&f.t())?;
        let pred = beta.matmul(&lambda.t())?;
        total.eval()?;
        pred.eval()?;
        totals.push(total.as_slice::<f32>().to_vec());
        preds.push(pred.as_slice::<f32>().to_vec());
    }
    Ok((totals, preds))
}
