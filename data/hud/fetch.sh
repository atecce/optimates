#!/bin/zsh
# HUD's Fair Market Rents (huduser.gov's API), every metro area, into
# cache/fmr/<year>/<entity>.json, kept. The token is read from Keybase
# (etc/hud/token) and never printed.
#
#     data/hud/fetch.sh 2026 [2025 ...]
cd ${0:A:h} || exit 1
tok=$(${KEYBASE:-/usr/local/bin/keybase} fs read /keybase/private/atec/etc/hud/token | tr -d ' \n\r') || exit 1
api=https://www.huduser.gov/hudapi/public/fmr
mkdir -p cache/fmr
[ -s cache/fmr/metros.json ] || curl -sf -H "Authorization: Bearer $tok" $api/listMetroAreas -o cache/fmr/metros.json || exit 1
ids=(${(f)"$(perl -MJSON::PP -e 'local $/; print map { "$_->{cbsa_code}\n" } @{decode_json(<STDIN>)}' < cache/fmr/metros.json)"})
for year in $@; do
  mkdir -p cache/fmr/$year
  n=0
  for id in $ids; do
    out=cache/fmr/$year/$id.json
    [ -s $out ] && continue
    curl -sf -H "Authorization: Bearer $tok" "$api/data/$id?year=$year" -o $out.partial && mv $out.partial $out && n=$((n+1)) || rm -f $out.partial
    sleep 0.4
  done
  echo "$year: $n fetched, $(ls cache/fmr/$year | wc -l | tr -d ' ') cached"
done
