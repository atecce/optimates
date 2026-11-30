//! The valuation models ranked per company (MODELS.md, "Per company"):
//! each model's typical error against the market, exp(mean |log(model /
//! market)|), over the month-ends where every model values the company, so
//! each is judged on the same months. For the tickers given, each model's
//! error and bias; then, over every company with two years of such months,
//! how often each model is the best, its median error and its mean rank.
//!
//!     cargo run --release -p store --example model_ranks [-- TICKER ...]

use std::collections::BTreeMap;
use std::error::Error;

use postgres::{Client, NoTls};

/// Each company's month-ends valued by every model: (ticker, model) ->
/// (typical error, mean log error, months).
const PER_COMPANY: &str = "
    WITH g AS (
        SELECT v.model, v.ticker, v.date, ln(v.value / m.market_cap) e
        FROM model_value v JOIN listing l USING (ticker)
             JOIN market m ON m.ticker = v.ticker AND m.date = v.date AND m.currency = l.currency
        WHERE m.market_cap > 0 AND v.value > 0),
    common AS (SELECT ticker, date FROM g GROUP BY ticker, date
               HAVING count(DISTINCT model) = (SELECT count(DISTINCT model) FROM g))
    SELECT g.ticker, g.model, exp(avg(abs(e))), avg(e), count(*)
    FROM g JOIN common USING (ticker, date) GROUP BY 1, 2";

fn main() -> Result<(), Box<dyn Error>> {
    let mut db = Client::connect(&store::default_url(), NoTls)?;
    let mut per: BTreeMap<String, Vec<(String, f64, f64, i64)>> = BTreeMap::new();
    for r in db.query(PER_COMPANY, &[])? {
        per.entry(r.get(0)).or_default().push((r.get(1), r.get(2), r.get(3), r.get(4)));
    }
    for models in per.values_mut() { models.sort_by(|a, b| a.1.total_cmp(&b.1)) }

    for t in std::env::args().skip(1) {
        let Some(models) = per.get(&t.to_uppercase()) else { println!("{}: no month-end every model values", t); continue };
        println!("{}, {} month-ends:", t.to_uppercase(), models[0].3);
        for (m, typical, bias, _) in models {
            println!("  {:<12} typically x{:.2}, bias {:+.2}", m, typical, bias);
        }
        println!();
    }

    // Every company with two years of common month-ends.
    let mut by_model: BTreeMap<String, (usize, Vec<f64>, Vec<usize>)> = BTreeMap::new();
    let mut companies = 0;
    for models in per.values().filter(|m| m.first().is_some_and(|x| x.3 >= 24)) {
        companies += 1;
        for (rank, (m, typical, _, _)) in models.iter().enumerate() {
            let e = by_model.entry(m.clone()).or_default();
            if rank == 0 { e.0 += 1 }
            e.1.push(*typical);
            e.2.push(rank + 1);
        }
    }
    println!("{} companies with two years of month-ends every model values:", companies);
    println!("  {:<12} {:>5} {:>15} {:>10}", "model", "best", "median error", "mean rank");
    let mut rows: Vec<_> = by_model.into_iter().collect();
    rows.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    for (m, (wins, mut typicals, ranks)) in rows {
        typicals.sort_by(f64::total_cmp);
        println!("  {:<12} {:>5} {:>14} {:>10.1}", m, wins, format!("x{:.2}", typicals[typicals.len() / 2]),
                 ranks.iter().sum::<usize>() as f64 / ranks.len() as f64);
    }
    Ok(())
}
