//! The owner's tax ledger (lib's equities::ledger): every taxable event in
//! the brokerage records, in order, with what it did to its year's taxable
//! income at the time; each year's totals; and a check against the
//! broker's own numbers: for each position held in a taxable account, the
//! broker's cost basis against the lots' cost plus the washed losses riding
//! in them (a broker adds a washed loss to the replacement's basis).
//!
//!     cargo run --release -p load --example ledger -- [FROM [TO]] [--carry-short N] [--carry-long N] > PRIVATE FILE
//!
//! The figures are the owner's: to standard output for a private file,
//! never to the repository.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use equities::lots::{book, dividend_of, follow, trades, wash_sales, Row};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).and_then(|v| v.replace(',', "").parse::<f64>().ok());
    let years: Vec<i32> = args.iter().filter(|a| a.len() == 4).filter_map(|a| a.parse().ok()).collect();
    let (from, to) = (years.first().copied().unwrap_or(0), years.get(1).or(years.first()).copied().unwrap_or(9999));
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let mut rows: Vec<Row> = Vec::new();
    for r in db.query(
        "SELECT a.name, coalesce(s.ticker, s.name, t.security_id, ''), coalesce(s.type, ''), t.date, coalesce(t.type, ''),
                coalesce(t.subtype, ''), coalesce(t.quantity, 0), coalesce(t.amount, 0), coalesce(a.subtype = 'ira', false), coalesce(t.name, '')
         FROM portfolio_transaction t JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         ORDER BY t.date, t.transaction_id", &[])? {
        let (account, mut security, kind, date, mut ty, subtype, quantity, mut amount, ira, name):
            (String, String, String, NaiveDate, String, String, f64, f64, bool, String) =
            (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5), r.get(6), r.get(7), r.get(8), r.get(9));
        // A dividend names its security only in its description (as the API attaches it).
        if security.is_empty() && subtype == "dividend" {
            let Some((s, a)) = dividend_of(&name) else { continue };
            (security, ty, amount) = (s, "dividend".into(), a);
        }
        if security.is_empty() { continue }
        rows.push(Row { account, security, kind, date, ty, quantity, amount, ira });
    }
    let entries = equities::ledger::ledger(rows.clone(), value("--carry-short").unwrap_or(0.0), value("--carry-long").unwrap_or(0.0), 3000.0);

    println!("Tax ledger, {} events in the records; each with the year so far after it and what it changed", entries.len());
    println!("{:10} {:28} {:22} {:7} {:>11} {:>11} {:>9} {:>9} {:>9} | {:>11} {:>11} {:>9} | {:>11} {:>11} {:>9}",
        "day", "account", "security", "what", "short", "long", "ordinary", "washed", "claimed",
        "taxed ST", "taxed LT", "deducted", "Δ ST", "Δ LT", "Δ deduct");
    let mut by_year: BTreeMap<i32, [f64; 7]> = BTreeMap::new();
    for e in &entries {
        let y = e.day.year();
        let t = by_year.entry(y).or_default();
        t[0] += e.short_term; t[1] += e.long_term; t[2] += e.ordinary; t[3] += e.washed; t[4] += e.claimed;
        (t[5], t[6]) = (e.taxed_short + e.taxed_long, e.deduction);
        if y < from || y > to { continue }
        println!("{} {:28} {:22} {:7} {:>11.2} {:>11.2} {:>9.2} {:>9.2} {:>9.2} | {:>11.2} {:>11.2} {:>9.2} | {:>11.2} {:>11.2} {:>9.2}",
            e.day, trunc(&e.account, 28), trunc(&e.security, 22), e.what, e.short_term, e.long_term, e.ordinary, e.washed, e.claimed,
            e.taxed_short, e.taxed_long, e.deduction, e.change_taxed_short, e.change_taxed_long, e.change_deduction);
    }
    println!("\nBy year: as reported after wash sales (short, long), dividends, losses washed and claimed; at the year's end, gains taxed and loss deducted");
    for (y, t) in &by_year {
        println!("  {} short {:>12.2} long {:>12.2} dividends {:>9.2} washed {:>10.2} claimed {:>10.2} | taxed {:>12.2} deducted {:>8.2}", y, t[0], t[1], t[2], t[3], t[4], t[5], t[6]);
    }

    // The broker's basis of what's held against the lots' cost and the washed losses in them.
    let iras: BTreeSet<String> = rows.iter().filter(|r| r.ira).map(|r| r.account.clone()).collect();
    let (taxable, everywhere) = trades(&rows);
    let b = book(&taxable);
    let washes = wash_sales(&b.realized, &everywhere);
    let d = follow(&washes, &b.realized, &everywhere, |a| iras.contains(a));
    let mut ours: BTreeMap<(String, String), (f64, f64, f64)> = BTreeMap::new();
    for l in &b.open { let e = ours.entry((l.account.clone(), l.security.clone())).or_default(); e.0 += l.quantity; e.1 += l.cost; }
    for h in &d.held { ours.entry((h.account.clone(), h.security.clone())).or_default().2 += h.loss; }
    println!("\nBasis of what's held, the broker's against the lots' cost plus the washed losses riding in them (taxable accounts):");
    println!("  {:28} {:22} {:>12} {:>12} {:>12} {:>12} {:>10} {:>12}", "account", "security", "shares", "broker basis", "lots' cost", "+ washed", "= ours", "difference");
    let (mut agree, mut differ) = (0, 0);
    for r in db.query(
        "SELECT a.name, coalesce(s.ticker, s.name, h.security_id), sum(coalesce(h.quantity, 0)), sum(h.cost_basis)
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND NOT coalesce(a.subtype = 'ira', false)
         GROUP BY 1, 2 ORDER BY 1, 2", &[])? {
        let (account, security, shares, basis): (String, String, f64, Option<f64>) = (r.get(0), r.get(1), r.get(2), r.get(3));
        let Some(basis) = basis else { continue };
        let (_, cost, washed) = ours.get(&(account.clone(), security.clone())).copied().unwrap_or_default();
        let diff = basis - (cost + washed);
        if diff.abs() < 0.05 { agree += 1; continue }
        differ += 1;
        println!("  {:28} {:22} {:>12.4} {:>12.2} {:>12.2} {:>12.2} {:>10.2} {:>12.2}", trunc(&account, 28), trunc(&security, 22), shares, basis, cost, washed, cost + washed, diff);
    }
    println!("  {} positions agree to the cent, {} differ (above)", agree, differ);
    Ok(())
}

fn trunc(s: &str, n: usize) -> String { s.chars().take(n).collect() }
