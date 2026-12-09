#!/bin/zsh
# UDR's asking rents by lease term (lib's equities::leases): each property
# in the given markets (California's by default), its main page (where it
# is) and its pricing page (each available unit at every term, each
# move-in day), into cache/udr/<date>/<market>/<city>/<property>/
# {main,pricing}.html, kept. A page every three seconds.
#
#     data/leases/fetch-udr.sh [DATE [MARKET ...]]
cd ${0:A:h} || exit 1
day=${1:-$(date +%F)}
shift 2>/dev/null
markets=($@)
(( $#markets )) || markets=(san-francisco-bay-area-apartments orange-county-apartments los-angeles-apartments salinas-apartments)
UA="Mozilla/5.0 (Macintosh; Intel Mac OS X 14_4) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15"
base=https://www.udr.com
sitemap=$(curl -sf -A "$UA" $base/sitemap.xml) || { echo "sitemap: failed" >&2; exit 1 }
n=0 failed=0
for m in $markets; do
  for url in ${(f)"$(print -r -- $sitemap | grep -oE '<loc>[^<]*' | sed 's/<loc>//' | grep "^$base/$m/[^/]*/[^/]*/\$" | sort -u)"}; do
    rel=${${url#$base/}%/}
    for page in main pricing; do
      dest=cache/udr/$day/$rel/$page.html
      [ -s $dest ] && continue
      mkdir -p ${dest:h}
      src=$url; [ $page = pricing ] && src=${url}apartments-pricing/
      if curl -sf -A "$UA" -o $dest.partial $src; then mv $dest.partial $dest; n=$((n+1)); else rm -f $dest.partial; failed=$((failed+1)); echo "failed $src" >&2; fi
      sleep 3
    done
  done
done
echo "udr $day: $n pages fetched, $failed failed"
