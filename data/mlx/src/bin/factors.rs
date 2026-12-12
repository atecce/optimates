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
    // Epochs over the training months, in a fixed stride order.
    let epochs = 20;
    for epoch in 0..epochs {
        let n = train.len();
        for i in 0..n {
            let month = train[(i * 7 + epoch * 13) % n];
            let (z, r) = month.arrays(li);
            let x = portfolios(&z, &r, month.n)?;
            // Scaled so each month weighs alike, whatever its returns' spread.
            let (value, grads) = step(&mut model, (&z, &r, &x))?;
            optimizer.update(&mut model, grads)?;
            value.eval()?;
            for (_, p) in model.parameters().flatten() { let p: &Array = p; p.eval()?; }
        }
    }
    // λ: the mean of the training months' factors.
    let mut lambda = vec![0.0f32; k as usize];
    for month in &train {
        let (z, r) = month.arrays(li);
        let f = model.factor.forward(&portfolios(&z, &r, month.n)?)?;
        f.eval()?;
        for (a, b) in lambda.iter_mut().zip(f.as_slice::<f32>()) { *a += b / train.len() as f32 }
    }
    let lambda_arr = Array::from_slice(&lambda, &[1, k]);
    let (mut sse_total, mut sse_pred, mut sst) = (0.0f64, 0.0f64, 0.0f64);
    for month in &test {
        let (z, r) = month.arrays(li);
        let beta = model.beta.forward(&z)?;
        let f = model.factor.forward(&portfolios(&z, &r, month.n)?)?;
        let total = beta.matmul(&f.t())?;
        let pred = beta.matmul(&lambda_arr.t())?;
        total.eval()?;
        pred.eval()?;
        for ((t, p), y) in total.as_slice::<f32>().iter().zip(pred.as_slice::<f32>()).zip(&month.r) {
            sse_total += ((y - t) as f64).powi(2);
            sse_pred += ((y - p) as f64).powi(2);
            sst += (*y as f64).powi(2);
        }
    }
    println!("SUM\t{}\t{}\t{}\t{}\t{}", k, year, sse_total, sse_pred, sst);
    Ok(())
}
