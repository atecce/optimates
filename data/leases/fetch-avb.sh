#!/bin/zsh
# AvalonBay's asking rents by lease term (lib's equities::leases): each
# community page in a state (California by default), then each available
# unit's page, which quotes every term from 2 to 24 months, into
# cache/avb/<date>/<state>/<city>/<community>/<unit>.html, kept. A page
# every three seconds.
#
#     data/leases/fetch-avb.sh [STATE [DATE]]      # STATE as AvalonBay spells it: california
cd ${0:A:h} || exit 1
state=${1:-california}
day=${2:-$(date +%F)}
UA="Mozilla/5.0 (Macintosh; Intel Mac OS X 14_4) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15"
base=https://www.avaloncommunities.com
sitemap=$(curl -sf -A "$UA" "$base/arc/outboundfeeds/avb-sitemap/?outputType=xml&_website=avalon-communities") || { echo "sitemap: failed" >&2; exit 1 }
communities=(${(f)"$(print -r -- $sitemap | grep -oE '<loc>[^<]*' | sed 's/<loc>//' | grep "^$base/$state/[^/]*/[^/]*/\$" | sort -u)"})
n=0 failed=0
for c in $communities; do
  rel=${c#$base/}; rel=${rel%/}
  page=$(curl -sf -A "$UA" $c) || { failed=$((failed+1)); echo "failed $c" >&2; sleep 3; continue }
  sleep 3
  for unit in ${(u)${(f)"$(print -r -- $page | grep -oE '/apartment/[A-Za-z0-9-]+' | sed 's#/apartment/##')"}}; do
    dest=cache/avb/$day/$rel/$unit.html
    [ -s $dest ] && continue
    mkdir -p ${dest:h}
    if curl -sfL -A "$UA" -o $dest.partial "$c""apartment/$unit/"; then mv $dest.partial $dest; n=$((n+1)); else rm -f $dest.partial; failed=$((failed+1)); echo "failed $c apartment/$unit" >&2; fi
    sleep 3
  done
done
echo "avb $state $day: ${#communities} communities, $n units fetched, $failed failed"
