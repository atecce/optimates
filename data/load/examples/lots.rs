//! The owner's tax lots, from the brokerage transactions in Postgres
//! (Plaid's and Robinhood's reports, portfolio_transaction), through lib's
//! equities::lots: the year's realized gains, short- and long-term, by
//! account; the open lots against today's holdings, checked; the gains not
//! yet realized, short- and long-term, and the lots turning long-term soon.
//! The lots are the taxable accounts' (an IRA's trades aren't taxed); the wash
//! sales look at every account's purchases, the IRA's too.
//!
//!     cargo run --release -p load --example lots [-- [YEAR] [--carry-short N] [--carry-long N] [--monthly FROM TO] [--limit 3000]] > ~/.plaid/reports/lots.txt
//!
//! With the losses carried in from last year (the Capital Loss Carryover
//! Worksheet's short- and long-term lines), it nets the year as Schedule D
//! does (lib's capital_gains) and says how much more gain could be
//! realized this year at no tax.
//!
//! The figures are the owner's: written to standard output for a private
//! file, never to the repository. Wash sales, option premiums in stock cost
//! and spin-offs aren't modelled (equities::lots): the 1099-B is the record.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use chrono::{Datelike, NaiveDate};
use equities::lots::{book, long_term, wash_sales, Event, Trade};
use postgres::{Client, NoTls};

fn main() -> Result<(), Box<dyn Error>> {
    let today = chrono::Local::now().date_naive();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| -> Result<Option<f64>, Box<dyn Error>> {
        let Some(i) = args.iter().position(|a| a == flag) else { return Ok(None) };
        let v = args.get(i + 1).ok_or(format!("{} needs an amount", flag))?;
        Ok(Some(v.replace(',', "").parse::<f64>().map_err(|_| format!("{} {}: not an amount", flag, v))?))
    };
    let (carry_short, carry_long, limit) = (value("--carry-short")?, value("--carry-long")?, value("--limit")?.unwrap_or(3000.0));
    let year: i32 = args.iter().find(|a| a.len() == 4 && a.parse::<i32>().is_ok()).map(|y| y.parse()).transpose()?.unwrap_or(today.year());
    let mut db = Client::connect(&load::default_url(), NoTls)?;

    let (mut trades, mut everywhere) = (Vec::new(), Vec::new());
    let mut splits = BTreeSet::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for r in db.query(
        "SELECT a.name, t.security_id, coalesce(s.ticker, s.name, t.security_id), coalesce(s.type, ''), t.date, t.type,
                coalesce(t.quantity, 0), coalesce(t.amount, 0),
                coalesce(a.subtype = 'ira', false)
         FROM portfolio_transaction t JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE t.security_id IS NOT NULL", &[])? {
        let (account, security, label, kind, date, ty, q, amount, ira): (String, String, String, String, NaiveDate, String, f64, f64, bool) =
            (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5), r.get(6), r.get(7), r.get(8));
        names.insert(security.clone(), label.clone());
        // By ticker: Plaid gives one holding several ids over time.
        let security = label;
        let event = match ty.as_str() {
            "buy" if q > 0.0 => Event::Buy { quantity: q, cost: amount },
            "sell" if q < 0.0 => Event::Sell { quantity: -q, proceeds: -amount },
            // Once per account, security and day (the reports repeat some).
            "split" if q > 0.0 && splits.insert((account.clone(), security.clone(), date)) => Event::Split { ratio: q },
            // An option expired, assigned or exercised: it closes at nothing,
            // the stock's side a buy or sale of its own.
            "transfer" if kind == "derivative" && q != 0.0 => Event::Expire,
            _ => continue,
        };
        let trade = Trade { account, security, date, event };
        if !ira { trades.push(trade.clone()) }
        everywhere.push(trade);
    }
    let b = book(&trades);
    let name = |s: &str| names.get(s).cloned().unwrap_or_else(|| s.to_string());

    println!("Tax lots, {} ({} trades, taxable accounts)\n", today, trades.len());
    println!("Realized in {}, by account:", year);
    let mut realized: BTreeMap<&str, [f64; 4]> = BTreeMap::new();
    for r in b.realized.iter().filter(|r| r.closed.year() == year) {
        let e = realized.entry(&r.account).or_default();
        if r.long_term { e[1] += r.gain(); e[3] += 1.0 } else { e[0] += r.gain(); e[2] += 1.0 }
    }
    let mut total = [0.0; 2];
    for (account, [st, lt, n_st, n_lt]) in &realized {
        println!("  {:32} short-term {:>14.2} ({:.0} lots)   long-term {:>14.2} ({:.0} lots)", account, st, n_st, lt, n_lt);
        total[0] += st;
        total[1] += lt;
    }
    println!("  {:32} short-term {:>14.2}              long-term {:>14.2}\n", "all", total[0], total[1]);
    // Every year the records cover: its gains realized by character, its
    // carryover chained through the netting (none into the first year, or
    // --carry-into-first ST,LT), its dividends, interest and margin
    // interest. What the returns should show, to check against what they
    // did.
    let first_carry = args.iter().position(|a| a == "--carry-into-first").and_then(|i| args.get(i + 1))
        .map(|v| v.split(',').map(|x| x.replace(['$', ' '], "").parse::<f64>().unwrap_or(0.0)).collect::<Vec<_>>()).unwrap_or_default();
    let mut by_year: BTreeMap<i32, [f64; 2]> = BTreeMap::new();
    for r in &b.realized {
        by_year.entry(r.closed.year()).or_default()[r.long_term as usize] += r.gain();
    }
    let mut cash: BTreeMap<(i32, String), f64> = BTreeMap::new();
    for r in db.query(
        "SELECT extract(year FROM t.date)::int, t.subtype, -sum(t.amount)
         FROM portfolio_transaction t JOIN portfolio_account a USING (account_id)
         WHERE a.subtype IS DISTINCT FROM 'ira' AND t.subtype IN ('dividend', 'interest', 'margin expense')
         GROUP BY 1, 2", &[])? {
        cash.insert((r.get(0), r.get(1)), r.get(2));
    }
    println!("By year (taxable accounts; the carryover chained from {}):", if first_carry.is_empty() { "none before the first year".to_string() } else { format!("{:?} into the first", first_carry) });
    println!("  {:4} {:>12} {:>12} | {:>10} {:>12} {:>12} | {:>12} {:>12} | {:>10} {:>9} {:>9} | {:>12} {:>12}", "year", "short-term", "long-term",
        "deducted", "carry ST", "carry LT", "taxed ST", "taxed LT", "dividends", "interest", "margin", "washed", "to the IRA");
    let all_washes = wash_sales(&b.realized, &everywhere);
    let mut washed: BTreeMap<i32, f64> = BTreeMap::new();
    for w in &all_washes { *washed.entry(w.sold.year()).or_default() += w.disallowed }
    // Replaced in the IRA: the loss isn't deferred into a taxable lot but
    // lost for good (Rev. Rul. 2008-5).
    let mut to_ira: BTreeMap<i32, f64> = BTreeMap::new();
    for w in all_washes.iter().filter(|w| w.by_account.contains("IRA")) { *to_ira.entry(w.sold.year()).or_default() += w.disallowed }
    let (mut cs, mut cl) = (first_carry.first().copied().unwrap_or(0.0), first_carry.get(1).copied().unwrap_or(0.0));
    for (y, [st, lt]) in &by_year {
        let n = equities::capital_gains::net(equities::capital_gains::Year { short_term: *st, long_term: *lt, short_carryover: cs, long_carryover: cl, limit });
        let c = |k: &str| cash.get(&(*y, k.to_string())).copied().unwrap_or(0.0);
        println!("  {:4} {:>12.2} {:>12.2} | {:>10.2} {:>12.2} {:>12.2} | {:>12.2} {:>12.2} | {:>10.2} {:>9.2} {:>9.2} | {:>12.2} {:>12.2}", y, st, lt,
            n.deduction, n.short_carryover, n.long_carryover, n.short_term_taxed, n.long_term_taxed, c("dividend"), c("interest"), -c("margin expense"),
            washed.get(y).copied().unwrap_or(0.0), to_ira.get(y).copied().unwrap_or(0.0));
        cs = n.short_carryover;
        cl = n.long_carryover;
    }
    println!("  (carryover into {}: short-term {:.2}, long-term {:.2}, by these records alone)\n", today.year() + 1, cs, cl);
    // Where the washed losses went (lib's lots::follow): claimed when the
    // replacement was sold, lost to the IRA, or still riding in shares held.
    let d = equities::lots::follow(&all_washes, &b.realized, &everywhere, |a| a.contains("IRA"));
    let held: f64 = d.held.iter().map(|h| h.loss).sum();
    let claimed: f64 = d.claimed.values().sum();
    println!("Washed losses followed through their replacements: {:.2} washed, {:.2} claimed since, {:.2} lost to the IRA, {:.2} still in shares held.",
        all_washes.iter().map(|w| w.disallowed).sum::<f64>(), claimed, d.lost, held);
    println!("  claimed by year: {}", d.claimed.iter().map(|(y, v)| format!("{} {:.2}", y, v)).collect::<Vec<_>>().join(", "));
    let mut by_security: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for h in &d.held {
        let e = by_security.entry(h.security.as_str()).or_default();
        e.0 += h.loss;
        e.1 += h.shares;
    }
    let mut rows: Vec<_> = by_security.into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
    println!("  still held, largest first (claimable when these shares are sold, with no purchase 30 days either side):");
    for (s, (loss, shares)) in rows.iter().take(25) {
        println!("    {:<22} {:>10.2} in {:.4} shares", s, loss, shares);
    }
    println!();
    if let Some(i) = args.iter().position(|a| a == "--year-detail") {
        let y: i32 = args.get(i + 1).ok_or("--year-detail needs a year")?.parse()?;
        let mut per: BTreeMap<String, [f64; 3]> = BTreeMap::new();
        for r in b.realized.iter().filter(|r| r.closed.year() == y) {
            let e = per.entry(name(&r.security)).or_default();
            e[r.long_term as usize] += r.gain();
            e[2] += r.proceeds;
        }
        let mut rows: Vec<_> = per.into_iter().collect();
        rows.sort_by(|a, b| (b.1[0] + b.1[1]).abs().total_cmp(&(a.1[0] + a.1[1]).abs()));
        println!("Largest gains and losses realized in {}:", y);
        for (s, [st, lt, p]) in rows.iter().take(15) { println!("  {:22} short {:>12.2} long {:>12.2} proceeds {:>12.2}", s, st, lt, p) }
        println!();
    }
    // --monthly FROM TO (years): each month's realized gains, its washed
    // losses and the securities washed most.
    if let Some(i) = args.iter().position(|a| a == "--monthly") {
        let from: i32 = args.get(i + 1).ok_or("--monthly needs two years")?.parse()?;
        let to: i32 = args.get(i + 2).ok_or("--monthly needs two years")?.parse()?;
        let mut months: BTreeMap<(i32, u32), [f64; 4]> = BTreeMap::new();
        for r in b.realized.iter().filter(|r| (from..=to).contains(&r.closed.year())) {
            let e = months.entry((r.closed.year(), r.closed.month())).or_default();
            e[r.long_term as usize] += r.gain();
            if r.gain() < 0.0 { e[3] += r.gain() }
        }
        let mut washed_by: BTreeMap<(i32, u32), BTreeMap<String, f64>> = BTreeMap::new();
        for w in all_washes.iter().filter(|w| (from..=to).contains(&w.sold.year())) {
            let k = (w.sold.year(), w.sold.month());
            months.entry(k).or_default()[2] += w.disallowed;
            *washed_by.entry(k).or_default().entry(name(&w.security)).or_default() += w.disallowed;
        }
        println!("By month, {} to {} (taxable accounts):", from, to);
        println!("  {:7} {:>12} {:>12} {:>12} {:>12}   {}", "month", "short-term", "long-term", "losses", "washed", "washed most");
        for ((y, m), [st, lt, washed, losses]) in &months {
            let mut most: Vec<(String, f64)> = washed_by.get(&(*y, *m)).map(|s| s.clone().into_iter().collect()).unwrap_or_default();
            most.sort_by(|a, b| b.1.total_cmp(&a.1));
            let most: Vec<String> = most.iter().take(3).map(|(s, v)| format!("{} {:.0}", s, v)).collect();
            println!("  {}-{:02} {:>12.2} {:>12.2} {:>12.2} {:>12.2}   {}", y, m, st, lt, losses, washed, most.join(", "));
        }
        println!();
    }

    if carry_short.is_some() || carry_long.is_some() {
        let y = equities::capital_gains::Year { short_term: total[0], long_term: total[1],
            short_carryover: carry_short.unwrap_or(0.0), long_carryover: carry_long.unwrap_or(0.0), limit };
        let n = equities::capital_gains::net(y);
        let room = equities::capital_gains::room(y);
        println!("Netted with the losses carried in (short {:.2}, long {:.2}), as realized so far:", y.short_carryover, y.long_carryover);
        println!("  taxed: short-term {:.2}, long-term {:.2}; deducted from ordinary income {:.2}", n.short_term_taxed, n.long_term_taxed, n.deduction);
        println!("  carried to next year: short-term {:.2}, long-term {:.2}", n.short_carryover, n.long_carryover);
        println!("  more gain realizable this year at no tax: {:.2} keeping the deduction, {:.2} giving it up\n", room.keeping_the_deduction, room.giving_up_the_deduction);
    }

    // Losses this year washed by a purchase within 30 days, in any account.
    let this_year: Vec<_> = b.realized.iter().filter(|r| r.closed.year() == year).cloned().collect();
    let washes = wash_sales(&this_year, &everywhere);
    let mut by: BTreeMap<(String, String), f64> = BTreeMap::new();
    for w in &washes { *by.entry((w.account.clone(), w.by_account.clone())).or_default() += w.disallowed }
    println!("Losses in {} washed by a purchase within 30 days (deferred into the new lot; lost for good when the purchase was in an IRA):", year);
    for ((sold_in, bought_in), d) in &by { println!("  sold in {:28} bought in {:28} {:>12.2}", sold_in, bought_in, d) }
    if by.is_empty() { println!("  none") }
    println!();

    // Today's holdings, as the broker reports them.
    let mut held: BTreeMap<(String, String), (f64, f64, Option<f64>)> = BTreeMap::new();
    for r in db.query(
        "SELECT a.name, coalesce(s.ticker, s.name, h.security_id), sum(coalesce(h.quantity, 0)), max(coalesce(h.price, 0)), sum(h.cost_basis)
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND a.subtype IS DISTINCT FROM 'ira'
         GROUP BY 1, 2", &[])? {
        held.insert((r.get(0), r.get(1)), (r.get(2), r.get(3), r.get(4)));
    }
    let mut open: BTreeMap<(String, String), (f64, f64)> = BTreeMap::new();
    for l in &b.open {
        let e = open.entry((l.account.clone(), l.security.clone())).or_default();
        e.0 += l.quantity;
        e.1 += l.cost;
    }
    println!("Open lots against today's holdings:");
    let (mut same, mut differ) = (0, Vec::new());
    let keys: BTreeSet<_> = open.keys().chain(held.keys()).cloned().collect();
    for k in &keys {
        let ours = open.get(k).copied().unwrap_or_default();
        let theirs = held.get(k).copied().unwrap_or_default();
        if (ours.0 - theirs.0).abs() <= 1e-3 * theirs.0.abs().max(1.0) { same += 1 } else { differ.push((k, ours, theirs)) }
    }
    println!("  {} positions agree on quantity, {} don't:", same, differ.len());
    for ((account, security), ours, theirs) in &differ {
        println!("    {:28} {:14} lots {:>12.4}, held {:>12.4}", account, name(security), ours.0, theirs.0);
    }
    let (mut basis_ours, mut basis_theirs) = (0.0, 0.0);
    for (k, (q, _, basis)) in &held {
        if let (Some(basis), Some(ours)) = (basis, open.get(k)) {
            if (ours.0 - q).abs() <= 1e-3 * q.abs().max(1.0) { basis_ours += ours.1; basis_theirs += basis }
        }
    }
    println!("  cost basis where quantities agree: lots {:.2}, broker {:.2}\n", basis_ours, basis_theirs);

    println!("Not yet realized, at today's prices:");
    let (mut st, mut lt) = (0.0, 0.0);
    let mut soon = Vec::new();
    for l in &b.open {
        // Only positions whose lots add up to what's held: elsewhere a lot
        // may have left by transfer, or a merger made it something else.
        let k = (l.account.clone(), l.security.clone());
        let Some((q, price, _)) = held.get(&k) else { continue };
        let ours = open.get(&k).map(|o| o.0).unwrap_or_default();
        if (ours - q).abs() > 1e-3 * q.abs().max(1.0) { continue }
        let gain = l.quantity * price - l.cost;
        if long_term(l.acquired, today) { lt += gain } else {
            st += gain;
            let turns = l.acquired.checked_add_months(chrono::Months::new(12)).unwrap().succ_opt().unwrap();
            if turns <= NaiveDate::from_ymd_opt(year + 1, 1, 31).unwrap() { soon.push((turns, l, gain)) }
        }
    }
    println!("  by the lots, where they add up to what's held: short-term {:.2}, long-term {:.2}", st, lt);
    // The broker's own: value less its cost basis, every position it gives
    // a basis for (wash sales and corporate actions applied), by account.
    for r in db.query(
        "SELECT a.name, sum(h.quantity * h.price - h.cost_basis), sum(h.quantity * h.price), count(*) FILTER (WHERE h.cost_basis IS NULL)
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding) AND a.subtype IS DISTINCT FROM 'ira'
           AND coalesce(s.type, '') <> 'cash'
         GROUP BY 1 ORDER BY 1", &[])? {
        let (account, gain, value, without): (String, Option<f64>, Option<f64>, i64) = (r.get(0), r.get(1), r.get(2), r.get(3));
        println!("  the broker's, {:28} {:>14.2} on a value of {:>14.2} ({} positions without a basis)", account, gain.unwrap_or(0.0), value.unwrap_or(0.0), without);
    }
    soon.sort_by_key(|s| s.0);
    println!("  short-term lots turning long-term by the end of next January:");
    for (turns, l, gain) in soon {
        println!("    {} {:28} {:14} {:>10.4} gain {:>12.2}", turns, l.account, name(&l.security), l.quantity, gain);
    }
    // Before harvesting a loss: a purchase of it in the last 30 days, in
    // any account, washes a sale made now (and one in the next 30 would).
    println!("\nPositions at a loss by the broker's basis, bought in the last 30 days in some account (a sale now would wash):");
    let mut watch = 0;
    for ((account, security), (q, price, basis)) in &held {
        let Some(basis) = basis else { continue };
        if q * price - basis >= 0.0 { continue }
        let recent: Vec<String> = everywhere.iter().filter(|t| &t.security == security && (today - t.date).num_days() <= 30 && matches!(t.event, Event::Buy { .. }))
            .map(|t| format!("{} {}", t.date, t.account)).collect();
        if recent.is_empty() { continue }
        watch += 1;
        println!("    {:28} {:14} loss {:>10.2}; bought {}", account, name(security), q * price - basis, recent.join(", "));
    }
    if watch == 0 { println!("    none") }
    println!("\n{} sales beyond the lots on record (shares transferred in?):", b.unmatched.len());
    for u in &b.unmatched {
        println!("    {} {:28} {:14} {:>10.4}", u.date, u.account, name(&u.security), u.quantity);
    }
    Ok(())
}
