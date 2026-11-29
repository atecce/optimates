#!/bin/zsh
# Nightly, after the S&P 500 push (06:00) and FRED (07:10): what is derived
# from the store rather than fetched for a list of tickers.
#
#   1. The car makers' lenders (auto/FINANCE.md), issuers with no listing,
#      from the filings edgar/nightly/all.sh fetched (it covers every filer).
#   2. Funds (funds/all.txt): the SEC's N-PORT data sets, a new zip each
#      quarter; when one arrives, the ISINs of the funds' stocks mapped to
#      tickers (figi-fetch, only those not yet asked) and every report written
#      again. Otherwise nothing.
#   3. The valuation models (MODELS.md) at every month-end, valued again from
#      the day's market values and filings: about fifteen seconds.
#
#     derived.sh
source ~/.profile
LIB=${LIB:-${0:A:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=nightly/log.derived.$(date +%Y%m%d-%H%M%S)
stamp=nightly/pushed.funds
failed=0

wait_for_network || exit 1
wait_for_stores || exit 1

echo "=== lenders" >> $log
./target/release/store-equities CIK38009 CIK804269 CIK834071 CIK864270 >> $log 2>&1 || failed=1

echo "=== funds" >> $log
./target/release/edgar-funds nport >> $log 2>&1 || failed=1
if [ -z "$(find edgar/cache/dera/nport -name '*.zip' -newer $stamp 2>/dev/null)" ] && [ -e $stamp ]; then
  echo "no new N-PORT data set" >> $log
else
  touch $stamp.next
  ./target/release/store-funds --list funds/all.txt >> $log 2>&1 || failed=1
  /opt/homebrew/opt/postgresql@17/bin/psql -d financials -At -c "select distinct isin from fund_holding where asset_category = 'EC' and isin is not null" \
    | ./target/release/figi-fetch - >> $log 2>&1 || failed=1
  ./target/release/store-funds --isins >> $log 2>&1 || failed=1
  (( failed )) || mv $stamp.next $stamp
fi

echo "=== valuation" >> $log
./target/release/store-valuation >> $log 2>&1 || failed=1

(( failed )) || mark_ok pub.atec.equities.derived
exit $failed
