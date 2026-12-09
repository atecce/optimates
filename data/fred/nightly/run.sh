#!/bin/zsh
# Daily: bring the FRED series in fred/rates.txt, macro.txt, realestate.txt, wages.txt and commodities.txt up to date, then load them
# into Postgres (load-fred writes only new and revised observations).
#
#     run.sh
#
# FRED publishes the Treasury yields (H.15) for each business day late that
# afternoon; this runs in the morning, for the day before.
LIB=${LIB:-${0:A:h:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=fred/nightly/log.$(date +%Y%m%d-%H%M%S)
wait_for "curl -s -o /dev/null -m 10 -A lib-fetch https://fred.stlouisfed.org/" || exit 1
wait_for "/opt/homebrew/opt/postgresql@17/bin/pg_isready -q" 600 || exit 1
# A few series fail most mornings (FRED refusing a burst, or the network
# not yet up after wake): once more a minute later, then load what came.
fetch() { ./target/release/fred-fetch --list fred/rates.txt --list fred/macro.txt --list fred/realestate.txt --list fred/wages.txt --list fred/commodities.txt --list fred/labor.txt >> $log 2>&1 }
fetch || { sleep 60; fetch } || echo "some series failed twice; loading the rest" >> $log
./target/release/load-fred >> $log 2>&1 || exit 1
# r*, the New York Fed's (Holston-Laubach-Williams), beside FRED's series.
./target/release/load-rstar >> $log 2>&1
mark_ok pub.atec.fred
