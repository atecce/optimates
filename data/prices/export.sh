#!/bin/zsh
# The listed companies' daily closes (Stooq's, adjusted: stooq_day) from
# the store into cache/, a CSV file a ticker ("YYYY-MM-DD,close", oldest
# first), for lib's build.rs to compile into equities::prices (the
# workspace's .cargo/config.toml points EQUITIES_PRICES here). cache/ isn't
# committed: the closes are a source's.
#
#     data/prices/export.sh        then: cargo build (it rebuilds equities)
cd ${0:A:h} || exit 1
url=${STORE_URL:-"host=localhost dbname=financials"}
mkdir -p cache
for t in $(grep -v '^#' tickers.txt); do
  psql "$url" -At -F, -c "SELECT date, close FROM stooq_day WHERE symbol = '$t' ORDER BY date" > cache/$t.csv || exit 1
  echo "$t: $(wc -l < cache/$t.csv | tr -d ' ') days"
done
