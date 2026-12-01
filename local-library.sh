#!/bin/zsh
# Build equities for this Mac only, as the Swift package an app can take in
# place of the released one, to try a change to the Rust before releasing
# it (release-library.sh). About ten seconds once the crates are built.
#
#     ./local-library.sh        # then, in the app's checkout:
#     OPTIMATES_EQUITIES_LOCAL=<the printed path> swift build
#
# The package goes to the workspace's target/local/Equities, never into an
# app's checkout.
set -euo pipefail
LIB=${0:A:h}
ROOT=$(git -C $LIB rev-parse --show-toplevel)
out=$ROOT/target/local
cd $LIB/apple
rm -rf Equities $out/Equities && mkdir -p $out
MACOSX_DEPLOYMENT_TARGET=14.0 CARGO_TARGET_DIR=$ROOT/target cargo swift package -p macos@14 -n Equities -y -r --swift-tools-version 5.9 > $out/build.log 2>&1 \
  || { tail -20 $out/build.log >&2; exit 1 }
mv Equities $out/
echo $out/Equities
