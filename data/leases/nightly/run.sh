#!/bin/zsh
# Weekly: the landlords' asking rents by lease term, read again and loaded
# (each week a snapshot, so the term premium's history builds): every
# Equity Residential property, AvalonBay's and UDR's California ones.
#
#     run.sh
LIB=${LIB:-${0:A:h:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=leases/nightly/log.$(date +%Y%m%d-%H%M%S)
wait_for "/opt/homebrew/opt/postgresql@17/bin/pg_isready -q" 600 || exit 1
./leases/fetch.sh >> $log 2>&1
./leases/fetch-avb.sh california >> $log 2>&1
./leases/fetch-udr.sh >> $log 2>&1
./target/release/load-leases leases/cache >> $log 2>&1 || exit 1
./leases/mirror.sh >> $log 2>&1
./target/release/lease-alerts >> $log 2>&1
mark_ok pub.atec.leases
