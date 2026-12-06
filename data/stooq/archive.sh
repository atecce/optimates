#!/bin/zsh
# Keep Stooq's bulk file each time it's downloaded: its file is today's
# listings and only recent delistings, so every download drops companies
# that have died since the last. The archive keeps a dated copy of each
# (archive/YYYY-MM-DD.zip, from the unzipped cache/data or the zip as
# downloaded), and the symbols each one dropped, extracted from the copy
# before it (archive/gone/<symbol>.txt, the last prices Stooq had): a
# record without survivorship from here on. Private, for personal use, as
# Stooq's data is: never in a shared cache.
#
#     stooq/archive.sh          # after downloading into stooq/cache
set -e
cd ${0:A:h}
mkdir -p archive/gone
day=$(date +%Y-%m-%d)
out=archive/$day.zip
if [ -e $out ]; then echo "already archived today: $out"; exit 0; fi
if [ -f cache/d_us_txt.zip ]; then
  cp cache/d_us_txt.zip $out
elif [ -d cache/data ]; then
  (cd cache && zip -qr ../$out data)
else
  echo "nothing in stooq/cache to archive" >&2; exit 1
fi
# The symbols in a zip: its files' names (aapl.us.txt), one a line.
symbols() { unzip -Z1 $1 | grep '\.txt$' | sed 's#.*/##' | sort -u }
before=$(ls archive/*.zip | grep -v "/$day.zip" | sort | tail -1 || true)
if [ -z "$before" ]; then
  echo "archived $out ($(symbols $out | wc -l | tr -d ' ') symbols); the first, nothing to compare"
  exit 0
fi
gone=$(comm -23 <(symbols $before) <(symbols $out))
n=0
for s in ${(f)gone}; do
  # Its path in the earlier zip, its last prices kept.
  p=$(unzip -Z1 $before | grep "/$s\$" | head -1)
  [ -n "$p" ] && unzip -p $before "$p" > archive/gone/$s && n=$((n + 1))
done
echo "archived $out; $n symbols gone since ${before:t:r}, kept in archive/gone"
