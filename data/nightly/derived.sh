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
#   3. Housing, weekly (Zillow monthly, BEA yearly): fetched, and written
#      beside FRED's series by load-housing.
#   4. The valuation models (MODELS.md) at every month-end, valued again from
#      the day's market values and filings: about fifteen seconds.
#   5. The characteristics' breakpoints at every month-end, published as the
#      `breakpoints` release's asset for the apps.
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
./target/release/load-equities CIK38009 CIK804269 CIK834071 CIK864270 >> $log 2>&1 || failed=1

echo "=== funds" >> $log
./target/release/edgar-funds nport >> $log 2>&1 || failed=1
if [ -z "$(find edgar/cache/dera/nport -name '*.zip' -newer $stamp 2>/dev/null)" ] && [ -e $stamp ]; then
  echo "no new N-PORT data set" >> $log
else
  touch $stamp.next
  ./target/release/load-funds --list funds/all.txt >> $log 2>&1 || failed=1
  /opt/homebrew/opt/postgresql@17/bin/psql -d financials -At -c "select distinct isin from fund_holding where asset_category = 'EC' and isin is not null" \
    | ./target/release/figi-fetch - >> $log 2>&1 || failed=1
  ./target/release/load-funds --isins >> $log 2>&1 || failed=1
  (( failed )) || mv $stamp.next $stamp
fi

echo "=== housing" >> $log
# Weekly: Zillow publishes monthly, BEA yearly; the macrohistory database
# is a fixed release, read from its cache. load-housing writes all three
# (and BEA's state and metro series) beside FRED's.
housing=nightly/pushed.housing
if [ -e $housing ] && [ -z "$(find $housing -mtime +6 2>/dev/null)" ]; then
  echo "housing written within the week" >> $log
else
  hfailed=0
  ./target/release/zillow-fetch >> $log 2>&1 || hfailed=1
  ./target/release/bea-fetch >> $log 2>&1 || hfailed=1
  ./target/release/load-housing >> $log 2>&1 || hfailed=1
  (( hfailed )) && failed=1 || touch $housing
fi

echo "=== valuation" >> $log
# And the last month-end's fitted models, published beside the breakpoints
# for the apps to value the companies they keep (valuation::Published).
if ./target/release/load-valuation load/published/models.json >> $log 2>&1; then
  gh release upload breakpoints load/published/models.json -R atecce/optimates --clobber >> $log 2>&1 || failed=1
else
  failed=1
fi

echo "=== characteristics" >> $log
# The characteristics' breakpoints at every month-end, published where the
# apps fetch them: the `breakpoints` release's asset (a few seconds).
if ./target/release/load-characteristics load/published/characteristics.json >> $log 2>&1; then
  gh release upload breakpoints load/published/characteristics.json -R atecce/optimates --clobber >> $log 2>&1 || failed=1
else
  failed=1
fi

(( failed )) || mark_ok pub.atec.equities.derived
exit $failed
