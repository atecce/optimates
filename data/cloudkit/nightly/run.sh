#!/bin/zsh
# Daily, after the FRED, Stooq and HUD jobs: their public files into
# CloudKit's public database, in both environments (the app reads
# Development, TestFlight builds included, until it moves to Production;
# Optimates.entitlements): every FRED series, each year of HUD's rents as one
# zip, and the daily closes of the companies of interest and the
# commodity funds. cloudkit-upload sends only what changed since its last
# upload; most mornings that's a few files.
#
#     run.sh
LIB=${LIB:-${0:A:h:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=cloudkit/nightly/log.$(date +%Y%m%d-%H%M%S)
up=../target/release/cloudkit-upload
wait_for "curl -s -o /dev/null -m 10 https://api.apple-cloudkit.com/" || exit 1
ok=1
for env in development production; do $up --environment $env --source fred --period daily fred/cache/*.csv >> $log 2>&1 || ok=0; done
zips=$(mktemp -d)
for y in hud/cache/fmr/20*(/); do
  (cd $y && zip -q -X -r $zips/fmr-${y:t}.zip .)
  for env in development production; do $up --environment $env --source hud --period ${y:t} $zips/fmr-${y:t}.zip >> $log 2>&1 || ok=0; done
done
rm -rf $zips
files=()
for s in $(grep -hv '^#' stooq/interest.txt stooq/commodities.txt | grep -v '^$' | tr 'A-Z' 'a-z'); do
  f=$(find stooq/cache/data/daily/us -name "$s.us.txt" | head -1)
  [[ -n $f ]] && files+=($f)
done
for env in development production; do $up --environment $env --source stooq --period daily $files >> $log 2>&1 || ok=0; done
(( ok )) || exit 1
mark_ok pub.atec.cloudkit
