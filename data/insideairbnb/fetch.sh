#!/bin/zsh
# Inside Airbnb's latest US snapshots (insideairbnb.com, CC BY 4.0): each
# city's listings.csv.gz, into cache/<state>/<city>/<date>/, kept. The site
# serves only each city's latest snapshot, so running this each quarter is
# what builds the history (and mirror.sh puts it in Keybase public).
#
#     data/insideairbnb/fetch.sh
cd ${0:A:h} || exit 1
mkdir -p cache
page=$(curl -sf -A "optimates/1.0 (personal research)" https://insideairbnb.com/get-the-data/) || { echo "get-the-data: failed" >&2; exit 1 }
for url in ${(f)"$(print -r -- $page | grep -o 'https://data.insideairbnb.com/united-states/[^"]*/data/listings.csv.gz' | sort -u)"}; do
  rel=${url#https://data.insideairbnb.com/united-states/}
  dest=cache/${rel%/data/listings.csv.gz}/listings.csv.gz
  [ -s $dest ] && continue
  mkdir -p ${dest:h}
  curl -sf -A "optimates/1.0 (personal research)" -o $dest.partial $url && mv $dest.partial $dest && echo "fetched ${dest:h}" || { rm -f $dest.partial; echo "failed $url" >&2 }
  sleep 1
done
