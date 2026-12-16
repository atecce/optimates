//! Each listed company's business, in its own words: the opening of Item 1
//! ("Business") of its latest 10-K whose main document is in the EDGAR
//! cache (edgar-documents fetches them), as text (lib's html::text), one
//! line each with its ticker and industry: what the embedding test reads
//! (Apple's NaturalLanguage against candle's MiniLM, examples/embeddings).
//!
//!     cargo run --release -p load --example filing_texts -- CACHE OUT.tsv [WORDS]

use std::error::Error;
use std::path::Path;

use postgres::{Client, NoTls};

/// The opening of Item 1: after the last "Item 1. Business" heading that
/// isn't the table of contents' (followed closely by "Item 1A"), `words`
/// words, stopping at Item 1A.
fn business(text: &str, words: usize) -> Option<String> {
    let lower = text.to_lowercase();
    let mut best = None;
    for (i, _) in lower.match_indices("item 1") {
        let rest = &lower[i..];
        let head: String = rest.chars().take(40).collect();
        if !(head.starts_with("item 1.") || head.starts_with("item 1 ") || head.starts_with("item 1:")) || !head.contains("business") { continue }
        // The table of contents lists Item 1A within a few lines.
        let near: String = rest.chars().take(400).collect();
        if near.chars().skip(10).collect::<String>().contains("item 1a") { continue }
        best = Some(i);
        break;
    }
    let start = best?;
    // Lowercase throughout, so positions agree (the models are uncased).
    let body = &lower[start..];
    let end = body.find("item 1a").unwrap_or(body.len());
    let out: Vec<&str> = body[..end].split_whitespace().skip(3).take(words).collect();
    (out.len() >= 50).then(|| out.join(" "))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cache = Path::new(args.first().ok_or("CACHE")?);
    let out = args.get(1).ok_or("OUT.tsv")?;
    let words: usize = args.get(2).and_then(|w| w.parse().ok()).unwrap_or(300);
    let mut db = Client::connect(&load::default_url(), NoTls)?;
    let listings: Vec<(String, i64, String)> = db.query(
        "SELECT DISTINCT ON (i.cik) l.ticker, i.cik, coalesce(i.sic, '') FROM listing l JOIN issuer i ON i.id = l.issuer_id WHERE i.cik IS NOT NULL ORDER BY i.cik, l.ticker", &[])?
        .iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect();
    let mut lines = Vec::new();
    for (ticker, cik, sic) in &listings {
        let dir = cache.join(cik.to_string());
        let Ok(subs) = std::fs::read_to_string(dir.join("submissions.json")) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&subs) else { continue };
        let recent = &v["filings"]["recent"];
        let (forms, accessions, docs) = (recent["form"].as_array(), recent["accessionNumber"].as_array(), recent["primaryDocument"].as_array());
        let (Some(forms), Some(accessions), Some(docs)) = (forms, accessions, docs) else { continue };
        // Newest first: the first 10-K whose main document is cached.
        let text = forms.iter().zip(accessions).zip(docs).filter(|((f, _), _)| f.as_str() == Some("10-K")).find_map(|((_, a), d)| {
            let path = dir.join(a.as_str()?.replace('-', "")).join(d.as_str()?);
            let html = std::fs::read_to_string(path).ok()?;
            business(&equities::html::text(&html), words)
        });
        if let Some(t) = text {
            lines.push(format!("{}\t{}\t{}", ticker, sic, t.replace(['\t', '\n'], " ")));
        }
    }
    std::fs::write(out, lines.join("\n") + "\n")?;
    eprintln!("{} of {} companies' business descriptions written to {}", lines.len(), listings.len(), out);
    Ok(())
}
