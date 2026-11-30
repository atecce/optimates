#!/bin/zsh
# Weekly: the sources' caches and the store, archived to Keybase as one
# compressed file each, so they survive this Mac:
#
#   /keybase/private/atec/optimates/data/<source>.tar.zst   each source's cache/
#   /keybase/private/atec/optimates/data/store.dump.zst     pg_dump of financials
#
# One file per cache, not a mirror: KBFS isn't mounted here, `keybase fs cp`
# copies one file at a time, and EDGAR's cache alone is hundreds of
# thousands of pages; compressed (zstd), the HTML, XML and CSV shrink several
# times. A cache unchanged since its last archive is skipped. Each archive is
# staged under tmp/archives (deleted after), uploaded as .part and then
# moved into place, so the copy there is always a whole one. The live
# caches stay local: the jobs read and write them.
#
#     archive.sh [SOURCE ...]     default: every source with a cache/, and the store
#
# Restore: keybase fs cp /keybase/private/atec/optimates/data/edgar.tar.zst . &&
#          zstd -dc edgar.tar.zst | tar -xf - -C edgar        # gives edgar/cache
#          zstd -dc store.dump.zst | pg_restore -d financials --clean
source ~/.profile
LIB=${LIB:-${0:A:h:h}}
cd $LIB || exit 1
source nightly/common.sh
log=nightly/log.archive.$(date +%Y%m%d-%H%M%S)
dest=/keybase/private/atec/optimates/data
stage=tmp/archives
stamps=nightly/archived
mkdir -p $stage $stamps
failed=0

# Upload $1 as $dest/$2, whole or not at all.
upload() {
  keybase fs cp $1 $dest/$2.part >> $log 2>&1 &&
    { keybase fs rm $dest/$2 >> $log 2>&1 || true } &&
    keybase fs mv $dest/$2.part $dest/$2 >> $log 2>&1
}

# keybase fs mkdir has no -p: each level, the existing ones failing harmlessly.
for d in ${dest:h} $dest; do keybase fs mkdir $d >> $log 2>&1 || true; done
sources=(${@:-${${(f)"$(ls -d */cache(N) 2>/dev/null)"}%/cache}})
for s in $sources; do
  [ -d $s/cache ] || { echo "$s: no cache" >> $log; continue }
  if [ -e $stamps/$s ] && [ -z "$(find $s/cache -newer $stamps/$s -print -quit)" ]; then
    echo "$s: unchanged since $(date -r $stamps/$s +%F)" >> $log; continue
  fi
  touch $stamps/$s.next
  echo "=== $s ($(du -sh $s/cache | cut -f1))" >> $log
  if tar -cf - -C $s cache 2>>$log | zstd -T0 -10 -q -o $stage/$s.tar.zst 2>>$log && upload $stage/$s.tar.zst $s.tar.zst; then
    echo "$s: $(du -h $stage/$s.tar.zst | cut -f1) archived" >> $log
    mv $stamps/$s.next $stamps/$s
  else
    echo "$s: failed" >> $log; failed=1
  fi
  rm -f $stage/$s.tar.zst
done

# The store, when no sources were named: Postgres, as pg_dump's custom
# format (pg_restore), compressed.
if (( $# == 0 )); then
  echo "=== store" >> $log
  if /opt/homebrew/opt/postgresql@17/bin/pg_dump -Fc -Z0 financials 2>>$log | zstd -T0 -10 -q -o $stage/store.dump.zst && upload $stage/store.dump.zst store.dump.zst; then
    echo "store: $(du -h $stage/store.dump.zst | cut -f1) archived" >> $log
  else
    echo "store: failed" >> $log; failed=1
  fi
  rm -f $stage/store.dump.zst
fi

(( failed )) || mark_ok pub.atec.optimates.archive
exit $failed
