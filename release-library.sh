#!/bin/zsh
# Publish the equities library (the accounting, pure) for
# Swift apps: build its xcframework (iOS, the iOS Simulator, macOS;
# release), zip it, and attach it to a GitHub release of atecce/optimates, tagged
# equities-YYYYMMDD-<commit>. Apps depend on it as a Swift package binary
# target by URL and checksum, so their builds (Xcode Cloud's included) never
# compile Rust.
#
#     ./release-library.sh [--dry-run] [--into DIR]
#
# Builds the commit at HEAD, which must be pushed to origin (the release's
# tag points at it), in a worktree under target/, so the generated package
# (cargo swift writes Equities/) never touches this checkout.
#
# --dry-run packages it and stops before releasing.
# --into DIR writes the released package into DIR/Equities: Package.swift
# pointing at the release, and the Swift bindings cargo swift generated with
# this very build, which must match the binary. (DIR is an app's checkout,
# e.g. ~/optimates.)
#
# From atecce/lib's archive/swift-charts:release-library.sh (2026-11), which
# did the same for lib's root crate.
set -euo pipefail
LIB=${0:A:h}
# The repository (atecce/optimates), whose workspace this crate is in: its
# worktrees and its target directory.
ROOT=$(git -C $LIB rev-parse --show-toplevel)
cd $LIB

into="" dry=0
while (( $# )); do
  case $1 in
    --dry-run) dry=1 ;;
    --into) into=${2:?--into needs a directory}; shift ;;
    *) echo "usage: release-library.sh [--dry-run] [--into DIR]" >&2; exit 2 ;;
  esac
  shift
done

sha=$(git rev-parse HEAD)
git fetch -q origin
(( dry )) || git branch -r --contains $sha | grep -q origin/ || { echo "commit $sha is not on origin: push it first" >&2; exit 1 }

# A clean checkout of HEAD, sharing this checkout's build cache.
work=$ROOT/target/library-worktree
git worktree remove --force $work 2>/dev/null || rm -rf $work
git worktree add -q --detach $work $sha
trap 'git -C $ROOT worktree remove --force $work 2>/dev/null || true' EXIT
# The published library with the daily closes compiled in (lib's
# equities::prices), from this checkout's data/prices/cache (a clone of
# the private keybase://private/atec/prices, which the worktree hasn't):
# the device has the companies' price history without a network.
prices=$ROOT/data/prices/cache
ls $prices/*.csv >/dev/null 2>&1 || { echo "no closes in $prices: clone keybase://private/atec/prices there, or run data/prices/export.sh" >&2; exit 1 }
(cd $work/apple && EQUITIES_PRICES=$prices IPHONEOS_DEPLOYMENT_TARGET=17.0 MACOSX_DEPLOYMENT_TARGET=14.0 CARGO_TARGET_DIR=$ROOT/target cargo swift package -p macos@14 ios@17 -n Equities -y -r --swift-tools-version 5.9)
crate=$work/apple

framework=$(cd $crate/Equities && ls -d *.xcframework | head -1)
module=${framework%.xcframework}
tag=equities-$(date +%Y%m%d)-$(git rev-parse --short=7 HEAD)
out=$ROOT/target/library-release
rm -rf $out && mkdir -p $out
# cargo swift puts every crate's C module (bibleFFI, equitiesFFI, ...) in one
# module.modulemap under Headers/<module>/. Xcode 26 and later find a module
# by a folder of its name, so only the first resolved ("Unable to resolve
# module dependency" in Xcode Cloud). Give each module its own folder:
# Headers/<module>/{<module>.h, module.modulemap}.
cp -R $crate/Equities/$framework $out/
for headers in $out/$framework/*/Headers; do
  shared=$headers/.shared
  mv $headers/$module $shared
  awk -v dir=$headers '
    /^module [A-Za-z0-9_]+ \{/ { name = $2; file = dir "/" name ".modulemap.part" }
    name != "" { print > file }
    /^\}/ { close(file); name = "" }
  ' $shared/module.modulemap
  for part in $headers/*.modulemap.part; do
    m=${${part:t}%.modulemap.part}
    mkdir -p $headers/$m
    mv $part $headers/$m/module.modulemap
    mv $shared/$m.h $headers/$m/
  done
  rm $shared/module.modulemap
  rmdir $shared 2>/dev/null || { echo "headers left without a module in $shared" >&2; exit 1 }
done
(cd $out && zip -qry $framework.zip $framework)
checksum=$(swift package compute-checksum $out/$framework.zip)
mkdir -p $out/Sources && cp $crate/Equities/Sources/Equities/*.swift $out/Sources/
cp $crate/Equities/Package.swift $out/Package.swift.generated
(( dry )) && { echo "packaged $out/$framework.zip (checksum $checksum); not released"; exit 0 }
url=https://github.com/atecce/optimates/releases/download/$tag/$framework.zip

gh release create $tag $out/$framework.zip --repo atecce/optimates --target $sha \
  --title "Equities $tag" \
  --notes "$framework (iOS, iOS Simulator, macOS) built from $sha by release-library.sh.

Swift package binary target:
    .binaryTarget(name: \"$module\", url: \"$url\", checksum: \"$checksum\")"

echo "url      $url"
echo "checksum $checksum"

# The Swift package as released: Package.swift pointing at this release, and
# the bindings built with it. Attached to the release as Equities.zip, so an
# app's cloud build can take the newest release whole (optimates'
# ci_post_clone.sh); --into writes it into an app's checkout.
pkg=$out/package/Equities
mkdir -p $pkg/Sources/Equities
cp $out/Sources/*.swift $pkg/Sources/Equities/
sed -e "s|.binaryTarget(name: \"$module\", path: \"./$framework\")|.binaryTarget(\n            name: \"$module\",\n            // release-library.sh in atecce/optimates, $tag ($sha)\n            url: \"$url\",\n            checksum: \"$checksum\"\n        )|" \
  $out/Package.swift.generated > $pkg/Package.swift
grep -q "$checksum" $pkg/Package.swift || { echo "could not point the package at the release" >&2; exit 1 }
(cd $out/package && zip -qry ../Equities.zip Equities)
gh release upload $tag $out/Equities.zip --repo atecce/optimates

if [[ -n $into ]]; then
  dest=${into:A}/Equities
  rm -rf $dest && cp -R $pkg $dest
  echo "wrote $dest"
fi
