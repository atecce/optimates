#!/bin/zsh
# Daily: HUD's Fair Market Rents brought up to date and loaded into
# Postgres. fetch.sh fetches only the metro-years not cached (next year's
# from HUD's September release, back to 2017, and any that failed before);
# load-hud writes only what isn't loaded. Most mornings that's nothing.
#
#     run.sh
LIB=${LIB:-${0:A:h:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=hud/nightly/log.$(date +%Y%m%d-%H%M%S)
wait_for "curl -s -o /dev/null -m 10 https://www.huduser.gov/" || exit 1
wait_for "/opt/homebrew/opt/postgresql@17/bin/pg_isready -q" 600 || exit 1
next=$(( $(date +%Y) + 1 ))
./hud/fetch.sh $(seq $next -1 2017) >> $log 2>&1 || exit 1
./target/release/load-hud >> $log 2>&1 || exit 1
mark_ok pub.atec.hud
