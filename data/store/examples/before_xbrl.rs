//! Residual income before XBRL, from the 10-K figures in a company's
//! `BEFORE_XBRL` (Apple's fiscal 1991–2010, NVIDIA's 1999–2010) and the
//! Tiingo price history: the same columns as `backtest`'s persistence
//! example prints from the XBRL years on.
//!
//!     cargo run --release -p store --example before_xbrl -- AAPL [R]     # R defaults to 0.09
//!     cargo run --release -p store --example before_xbrl -- NVDA [R]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ticker = std::env::args().nth(1).ok_or("a ticker: AAPL or NVDA")?.to_uppercase();
    let r: f64 = std::env::args().nth(2).map(|s| s.parse()).transpose()?.unwrap_or(0.09);
    let years: &[equities::Annual] = match ticker.as_str() {
        "AAPL" => &equities::companies::aapl::BEFORE_XBRL,
        "NVDA" => &equities::companies::nvda::BEFORE_XBRL,
        _ => return Err(format!("no 10-Ks before XBRL for {ticker}").into()),
    };
    let prices = tiingo::Cache::new(tiingo::Cache::default_dir()).prices(&ticker)?;
    println!("{:<11} {:>6} {:>9} {:>9} {:>6} {:>7} {:>8}", "year end", "ROE", "x ($bn)", "M ($bn)", "M/B", "ω impl", "growth");
    for y in years {
        // The close on the year end, or the last trading day before it
        // (unadjusted: in that day's shares, as the cover counts them).
        let close = prices.iter().filter(|p| p.day().is_some_and(|d| d <= y.year_end)).last().map(|p| p.close);
        let m = close.map(|c| c * y.shares / 1e3);
        let x = y.prior_equity.map(|b| y.net_income - r * b);
        let implied = match (m, x) {
            (Some(m), Some(x)) if x > 0.0 && m * 1e3 > y.equity => {
                let (mm, b, xx) = (m * 1e3, y.equity, x);
                Some((1.0 + r) * (mm - b) / (xx + mm - b))
            },
            _ => None,
        };
        println!("{:<11} {:>6} {:>9} {:>9} {:>6} {:>7} {:>8}", y.year_end,
            y.prior_equity.map(|b| format!("{:.0}%", y.net_income / b * 100.0)).unwrap_or_default(),
            x.map(|x| format!("{:.2}", x / 1e3)).unwrap_or_default(),
            m.map(|m| format!("{:.1}", m)).unwrap_or_default(),
            m.map(|m| format!("{:.1}", m * 1e3 / y.equity)).unwrap_or_default(),
            implied.map(|o| format!("{:.2}", o)).unwrap_or_default(),
            implied.map(|o| format!("{:+.1}%", (o - 1.0) * 100.0)).unwrap_or_default());
    }
    Ok(())
}
