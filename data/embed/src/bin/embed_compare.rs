//! How well each set of vectors finds companies alike: for each company,
//! its five nearest by cosine similarity, and how many share its industry
//! (the SIC code's first two digits, and first three), against what five
//! companies drawn at random would share.
//!
//!     embed-compare NAME=FILE.tsv ...      # lines "ticker \t sic \t v1,v2,…"

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    // --show T,U,…: those companies' five nearest, for each set.
    let show: Vec<String> = std::env::args().skip_while(|a| a != "--show").nth(1).map(|s| s.split(',').map(String::from).collect()).unwrap_or_default();
    println!("{:<12} {:>9} {:>14} {:>14} {:>16}", "vectors", "companies", "same 2 digits", "same 3 digits", "by chance (2, 3)");
    for arg in std::env::args().skip(1).filter(|a| a.contains('=')) {
        let (name, path) = arg.split_once('=').ok_or("NAME=FILE")?;
        let rows: Vec<(String, String, Vec<f32>)> = std::fs::read_to_string(path)?.lines().filter_map(|l| {
            let f: Vec<&str> = l.splitn(3, '\t').collect();
            let v: Vec<f32> = f.get(2)?.split(',').filter_map(|x| x.parse().ok()).collect();
            (f[1].len() >= 3 && !v.is_empty()).then(|| (f[0].to_string(), f[1].to_string(), v))
        }).collect();
        let n = rows.len();
        let (mut two, mut three) = (0usize, 0usize);
        for (i, a) in rows.iter().enumerate() {
            let mut sims: Vec<(f32, usize)> = rows.iter().enumerate().filter(|(j, _)| *j != i)
                .map(|(j, b)| (a.2.iter().zip(&b.2).map(|(x, y)| x * y).sum::<f32>(), j)).collect();
            sims.sort_by(|x, y| y.0.total_cmp(&x.0));
            if show.contains(&a.0) {
                let near: Vec<String> = sims.iter().take(5).map(|(s, j)| format!("{} ({:.2})", rows[*j].0, s)).collect();
                println!("  {} {}: {}", name, a.0, near.join(", "));
            }
            for (_, j) in sims.iter().take(5) {
                two += (rows[*j].1[..2] == a.1[..2]) as usize;
                three += (rows[*j].1[..3] == a.1[..3]) as usize;
            }
        }
        // Chance: the share of other companies with the same prefix, averaged.
        let chance = |k: usize| rows.iter().enumerate().map(|(i, a)| rows.iter().enumerate().filter(|(j, b)| *j != i && b.1[..k] == a.1[..k]).count() as f64 / (n - 1) as f64).sum::<f64>() / n as f64;
        println!("{:<12} {:>9} {:>13.0}% {:>13.0}% {:>9.0}%, {:.0}%", name, n, 100.0 * two as f64 / (5 * n) as f64, 100.0 * three as f64 / (5 * n) as f64, 100.0 * chance(2), 100.0 * chance(3));
    }
    Ok(())
}
