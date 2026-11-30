# data

What fills the store the server reads: each source fetches, caches and
reads its own format into equities' items (atecce/lib's `equities`, pure),
and store writes them to Postgres, where the API (`../src/main.rs`) and
Grafana read them.

    edgar/ edinet/ mops/   filings: the SEC's, Japan's, Taiwan's
    fred/ tiingo/ stooq/   rates and series; daily prices; month-end
                           total-return prices for every US symbol
    french/ zillow/ bea/   the Fama-French factors; home values and rents;
    macrohistory/          regional prices; returns on everything since 1870
    figi/                  ISINs to tickers (funds' holdings)
    plaid/                 the portfolio, read-only
    store/                 Postgres: its migrations, the batch jobs
                           (store-equities, store-valuation, ...), and the
                           studies that read it (examples/)
    nightly/               the launchd jobs (each source's own beside it)
    grafana/ tunnel/       the dashboards; the Cloudflare tunnel
    sp500/ dow/ nikkei/    the lists of companies fetched
    taiwan/ funds/ auto/

    cargo build --release --workspace     # from the repository's root
    cargo run --release -p store --example valuation_gap

The workspace builds into `../target`; `target` here links to it, so the
nightly scripts, which run from this directory, find `./target/release`.
Each source caches under its own `cache/` (not committed).

Its history, and the notes on the data (DATA.md), came from atecce/equities
(2026-05-25 to 2026-11-29), replayed here; the pure part went back to
atecce/lib.
