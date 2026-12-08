#!/bin/zsh
# Landlords' asking rents by lease term (lib's equities::leases): every
# property page of Equity Residential's (equityapartments.com), each
# available unit quoted at every term it offers, into
# cache/eqr/<date>/<market>/<neighborhood>/<property>.html, kept: each
# snapshot is a day's quotes, and the history is built by running this
# each week. California's markets first. A page every three seconds.
#
#     data/leases/fetch.sh [DATE]
cd ${0:A:h} || exit 1
day=${1:-$(date +%F)}
UA="Mozilla/5.0 (Macintosh; Intel Mac OS X 14_4) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15"
sitemap=$(curl -sf -A "$UA" https://www.equityapartments.com/sitemap.xml) || { echo "sitemap: failed" >&2; exit 1 }
# A property's page is <market>/<neighborhood>/<property>.
pages=(${(f)"$(print -r -- $sitemap | grep -oE '<loc>[^<]*' | sed 's/<loc>//; s/:443//' | awk -F/ 'NF==6' | grep -v -- '-reviews$' | sort -u)"})
california='/(los-angeles|san-francisco-bay|orange-county|san-diego|inland-empire)/'
n=0 failed=0
for url in $(print -l $pages | grep -E "$california"; print -l $pages | grep -vE "$california"); do
  rel=${url#https://www.equityapartments.com/}
  dest=cache/eqr/$day/$rel.html
  [ -s $dest ] && continue
  mkdir -p ${dest:h}
  if curl -sf -A "$UA" -o $dest.partial $url; then mv $dest.partial $dest; n=$((n+1)); else rm -f $dest.partial; failed=$((failed+1)); echo "failed $url" >&2; fi
  sleep 3
done
echo "eqr $day: $n fetched, $failed failed"
