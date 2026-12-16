#!/bin/zsh
# Daily, after the FRED, Stooq and HUD jobs: their public files into
# CloudKit's public database, in both environments (the app reads
# Development, TestFlight builds included, until it moves to Production;
# Optimates.entitlements): every FRED series, each year of HUD's rents as one
# zip, the daily closes of the companies of interest and the
# commodity funds, and every company's dashboard (export-dashboards).
# cloudkit-upload sends only what changed since its last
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
# The conditional factor model's reading of each company, once a month
# (load-factors leaves a month already written), for the dashboards.
features=$(mktemp -d)
../target/release/load-valuation --export-features $features/features.csv >> $log 2>&1 \
  && ../target/release/load-factors $features/features.csv >> $log 2>&1 || ok=0
rm -rf $features
# Surprises worth a glance: held companies' own moves, the market taken
# out, recorded when far past their usual (load-surprises); nothing sent.
../target/release/load-surprises >> $log 2>&1 || ok=0
# The listed companies' 10-Qs and 10-Ks, fetched as filed, and read for
# the automakers' vehicles and each company's product lines
# (edgar/quarterly.txt), for the dashboards.
../target/release/edgar-documents --quarterly --list edgar/quarterly.txt >> $log 2>&1 \
  && ../target/release/load-metrics --filings --list edgar/quarterly.txt >> $log 2>&1 || ok=0
# Every company's whole dashboard, as the API serves it: a server that
# checks nothing, on this machine only, for the minutes the export takes.
../target/release/optimates --no-access --listen 127.0.0.1:8788 >> $log 2>&1 &
server=$!
for i in {1..30}; do curl -s -o /dev/null 127.0.0.1:8788/health && break; sleep 1; done
dashboards=$(mktemp -d)
../target/release/export-dashboards --out $dashboards >> $log 2>&1 || ok=0
kill $server
for env in development production; do $up --environment $env --source dashboard --period daily $dashboards/*.pb >> $log 2>&1 || ok=0; done
rm -rf $dashboards
(( ok )) || exit 1
mark_ok pub.atec.cloudkit
