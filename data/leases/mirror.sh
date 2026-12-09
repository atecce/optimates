#!/bin/zsh
# Each snapshot of the landlords' quotes (lease_quote with its property)
# as a gzipped CSV, mirrored where the devices read public data: Keybase
# public (var/leases/<date>.csv.gz) and CloudKit's public database
# (DataFile leases/<date>.csv.gz). Each is written again and its copies
# replaced where it changed (a snapshot still loading); cloudkit-upload
# sends only what changed.
#
#     data/leases/mirror.sh
cd ${0:A:h} || exit 1
KEYBASE=${KEYBASE:-/usr/local/bin/keybase}
PSQL=${PSQL:-/opt/homebrew/opt/postgresql@17/bin/psql}
dest=/keybase/public/atec/var/leases
$KEYBASE fs stat $dest >/dev/null 2>&1 || $KEYBASE fs mkdir $dest
mkdir -p mirror
for day in $($PSQL -At financials -c "SELECT DISTINCT snapshot FROM lease_quote ORDER BY 1"); do
  f=mirror/$day.csv.gz
  $PSQL -At financials -c "\copy (SELECT q.source, q.snapshot, p.name, p.address, p.city, p.state, p.zip, p.latitude, p.longitude, q.url, q.unit, q.bedrooms, q.sqft, q.available, q.months, q.price, q.furnished FROM lease_quote q JOIN lease_property p USING (source, url) WHERE q.snapshot = '$day' ORDER BY q.source, q.url, q.unit, q.available, q.months, q.furnished) TO STDOUT WITH CSV HEADER" | gzip -n > $f
  if ! $KEYBASE fs read $dest/$day.csv.gz 2>/dev/null | cmp -s - $f; then
    $KEYBASE fs rm $dest/$day.csv.gz 2>/dev/null
    $KEYBASE fs cp $f $dest/$day.csv.gz
  fi
done
for env in development production; do ../../target/release/cloudkit-upload --environment $env --source leases --period weekly mirror/*.csv.gz; done
