//! A neural valuation model trained by Apple's MLX on the Mac's GPU,
//! against boosted trees (lib's learn, forust-ml, on the CPU): each
//! predicting log price-to-book from the valuation inputs (book, returns
//! on it, cash flow, leverage, R&D, the cost of equity, persistence), each
//! company valued by a model that never saw it that month (load-valuation's
//! folds), on each December since 2016 and the latest month, trained on the
//! month itself or on the five years up to it. Scored by the typical error
//! (the geometric mean of how far off each value is), and timed.
//!
//! The network: the inputs standardized (missing ones zero, beside a flag),
//! two hidden layers of 64 with ReLU, trained by Adam on the squared error
//! in mini-batches.
//!
//!     load-valuation --export-features features.csv
//!     mlx-valuation features.csv [--cpu]

use std::collections::BTreeMap;
use std::error::Error;
use std::time::Instant;

use equities::learn::{fit_predict, Learner};
use mlx_rs::error::Exception;
use mlx_rs::losses::MseLoss;
use mlx_rs::module::{Module, ModuleParameters};
use mlx_rs::nn::{self, Linear, Relu, Sequential};
use mlx_rs::optimizers::{Adam, Optimizer};
use mlx_rs::Array;

const FEATURES: &[&str] = &["log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book", "leverage", "rnd_to_book", "cost_of_equity", "persistence"];
const FOLDS: usize = 5;

struct Row { date: String, fold: usize, log_pb: f64, x: Vec<f64> }

fn read(path: &str) -> Result<Vec<Row>, Box<dyn Error>> {
    let mut r = csv::Reader::from_path(path)?;
    let header: Vec<String> = r.headers()?.iter().map(String::from).collect();
    let col = |name: &str| header.iter().position(|h| h == name).ok_or(format!("no column {}", name));
    let (date, fold, log_pb) = (col("date")?, col("fold")?, col("log_pb")?);
    let features: Vec<usize> = FEATURES.iter().map(|f| col(f)).collect::<Result<_, _>>()?;
    let mut rows = Vec::new();
    for rec in r.records() {
        let rec = rec?;
        let num = |i: usize| rec[i].parse::<f64>().unwrap_or(f64::NAN);
        let row = Row { date: rec[date].to_string(), fold: rec[fold].parse()?, log_pb: num(log_pb), x: features.iter().map(|i| num(*i)).collect() };
        if row.log_pb.is_finite() { rows.push(row) }
    }
    Ok(rows)
}

/// The training rows' means and spreads, for standardizing; then each row
/// standardized (clipped to ±5), missing as zero beside a flag.
fn standardize(train: &[&Row]) -> impl Fn(&Row) -> Vec<f32> {
    let k = FEATURES.len();
    let (mut mean, mut sd) = (vec![0.0; k], vec![1.0; k]);
    for j in 0..k {
        let v: Vec<f64> = train.iter().map(|r| r.x[j]).filter(|x| x.is_finite()).collect();
        if v.len() > 1 {
            mean[j] = v.iter().sum::<f64>() / v.len() as f64;
            sd[j] = (v.iter().map(|x| (x - mean[j]).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt().max(1e-9);
        }
    }
    move |r: &Row| (0..k).flat_map(|j| if r.x[j].is_finite() { [(((r.x[j] - mean[j]) / sd[j]).clamp(-5.0, 5.0)) as f32, 0.0] } else { [0.0, 1.0] }).collect()
}

fn network(inputs: i32) -> Result<Sequential, Exception> {
    Ok(Sequential::new()
        .append(Linear::new(inputs, 64)?).append(Relu)
        .append(Linear::new(64, 64)?).append(Relu)
        .append(Linear::new(64, 1)?))
}

/// Trained on `train`, its predictions for `test`.
fn mlx_fit_predict(train: &[Vec<f32>], y: &[f32], test: &[Vec<f32>], epochs: usize) -> Result<Vec<f64>, Exception> {
    let k = train[0].len() as i32;
    let mut model = network(k)?;
    let mut optimizer = Adam::new(1e-3);
    let loss = |m: &mut Sequential, (x, y): (&Array, &Array)| -> Result<Array, Exception> {
        let p = m.forward(x)?;
        MseLoss::new().apply(&p, y)
    };
    let mut step = nn::value_and_grad(loss);
    let batch = 256;
    let n = train.len();
    // A fixed shuffle per epoch (a simple stride), so runs repeat.
    for epoch in 0..epochs {
        let offset = (epoch * 7919) % n.max(1);
        let order: Vec<usize> = (0..n).map(|i| (i * 7 + offset) % n).collect();
        for chunk in order.chunks(batch) {
            let xs: Vec<f32> = chunk.iter().flat_map(|i| train[*i].iter().copied()).collect();
            let ys: Vec<f32> = chunk.iter().map(|i| y[*i]).collect();
            let x = Array::from_slice(&xs, &[chunk.len() as i32, k]);
            let t = Array::from_slice(&ys, &[chunk.len() as i32, 1]);
            let (loss, grads) = step(&mut model, (&x, &t))?;
            optimizer.update(&mut model, grads)?;
            // MLX is lazy: evaluate each step, or the whole training builds
            // one graph that the GPU meets only at the end.
            loss.eval()?;
            for (_, p) in model.parameters().flatten() { let p: &Array = p; p.eval()?; }
        }
    }
    let xs: Vec<f32> = test.iter().flat_map(|r| r.iter().copied()).collect();
    let p = model.forward(&Array::from_slice(&xs, &[test.len() as i32, k]))?;
    p.eval()?;
    Ok(p.as_slice::<f32>().iter().map(|v| *v as f64).collect())
}

fn main() -> Result<(), Box<dyn Error>> {
    let rows = read(&std::env::args().nth(1).ok_or("features.csv")?)?;
    // --cpu: MLX on the CPU (its Metal backend failed on macOS 14.4 with Xcode
    // 15.4: "Command buffer execution failed"); the GPU otherwise.
    let device = if std::env::args().any(|a| a == "--cpu") { mlx_rs::Device::cpu() } else { mlx_rs::Device::gpu() };
    mlx_rs::Device::set_default(&device);
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows { *count.entry(r.date.clone()).or_default() += 1 }
    let most = count.values().copied().max().unwrap_or(0);
    let mut dates: Vec<String> = count.keys().filter(|d| d[5..7] == *"12" && d[..4] >= *"2016").cloned().collect();
    if let Some(last) = count.iter().rev().find(|(_, n)| **n * 2 >= most).map(|(d, _)| d.clone()) { if !dates.contains(&last) { dates.push(last) } }
    let all_dates: Vec<String> = count.keys().cloned().collect();
    // --only DATE: that test date alone (a process each: MLX 0.21 fails after
    // many trainings in one process on this Mac).
    if let Some(only) = std::env::args().skip_while(|a| a != "--only").nth(1) { dates.retain(|d| *d == only) }
    // Absolute log errors and seconds, by learner and window.
    let mut errors: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut seconds: BTreeMap<String, f64> = BTreeMap::new();
    for date in &dates {
        let i = all_dates.iter().position(|d| d == date).unwrap();
        let five_years: Vec<&String> = all_dates[i.saturating_sub(60)..=i].iter().collect();
        for (window, span) in [("the month", vec![date]), ("five years", five_years)] {
            for fold in 0..FOLDS {
                let train: Vec<&Row> = rows.iter().filter(|r| r.fold != fold && span.contains(&&r.date)).collect();
                let test: Vec<&Row> = rows.iter().filter(|r| r.fold == fold && r.date == *date).collect();
                if train.len() < 50 || test.is_empty() { continue }
                let y: Vec<f64> = train.iter().map(|r| r.log_pb).collect();
                // Boosted trees (forust), on the raw inputs.
                let t0 = Instant::now();
                let p = fit_predict(Learner::BoostedTrees { rounds: 300, depth: 5, learning_rate: 0.1, classify: false },
                                    train.iter().map(|r| r.x.clone()).collect(), y.clone(), test.iter().map(|r| r.x.clone()).collect());
                *seconds.entry(format!("boosted trees, {}", window)).or_default() += t0.elapsed().as_secs_f64();
                for (r, v) in test.iter().zip(&p) { errors.entry(format!("boosted trees, {}", window)).or_default().push((v - r.log_pb).abs()) }
                // The network (MLX, on the GPU).
                let z = standardize(&train);
                let (tx, ty): (Vec<Vec<f32>>, Vec<f32>) = (train.iter().map(|r| z(r)).collect(), y.iter().map(|v| *v as f32).collect());
                let ex: Vec<Vec<f32>> = test.iter().map(|r| z(r)).collect();
                let epochs = if window == "the month" { 200 } else { 8 };
                let t0 = Instant::now();
                let p = mlx_fit_predict(&tx, &ty, &ex, epochs)?;
                *seconds.entry(format!("MLX network, {}", window)).or_default() += t0.elapsed().as_secs_f64();
                for (r, v) in test.iter().zip(&p) { errors.entry(format!("MLX network, {}", window)).or_default().push((v - r.log_pb).abs()) }
            }
        }
        // Each date's scores as they come, then the totals at the end.
        let score = |name: &str| errors.get(name).map(|e| format!("{:.3}x", (e.iter().sum::<f64>() / e.len() as f64).exp())).unwrap_or("-".into());
        println!("{}: trees {} / {}, MLX {} / {} (the month / five years, cumulative)", date,
                 score("boosted trees, the month"), score("boosted trees, five years"), score("MLX network, the month"), score("MLX network, five years"));
    }
    // The raw sums, for adding up across processes.
    for (name, e) in &errors { println!("SUM\t{}\t{}\t{}\t{}", name, e.iter().sum::<f64>(), e.len(), seconds[name]) }
    println!("{} test dates, {} folds each; typical error of price-to-book, out of fold", dates.len(), FOLDS);
    for (name, e) in &errors {
        println!("  {:<28} {:.3}×  ({} values, {:.1} s training and predicting)", name, (e.iter().sum::<f64>() / e.len() as f64).exp(), e.len(), seconds[name]);
    }
    Ok(())
}
