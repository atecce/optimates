#!/bin/zsh
# Daily: the S&P 500's prices into the tiingo cache, after US markets close.
# Lists of more than 60 companies don't fetch prices in nightly/run.sh (the
# free plan's 50 requests an hour); this fetches them, paced by tiingo-fetch
# itself (about ten hours for 500), so the 4 a.m. run finds them fresh and
# recomputes those companies' market values.
#
#     tiingo/nightly/run.sh [LIST ...]     default: sp500/all.txt
#
# The plan's 500 symbols a month count distinct symbols: the same list every
# day stays within it.
LIB=${LIB:-${0:A:h:h:h}}
cd $LIB || exit 1
source ~/.profile
source nightly/common.sh
wait_for_network || exit 1
log=tiingo/nightly/log.$(date +%Y%m%d-%H%M%S)
lists=(${@:-sp500/all.txt})
args=()
for l in $lists; do args+=(--list $l); done
./target/release/tiingo-fetch ${=args} >> $log 2>&1
status=$?
mark_ok pub.atec.tiingo
exit $status
