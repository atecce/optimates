#!/bin/zsh
# Proto/equities/v1/records.proto from the uniffi records: the Rust types
# (lib's equities, the apple crate) are the contract, and the wire's
# messages are generated from them (protogen's records-proto, reading the
# metadata uniffi puts in the apps' static library).
#
#     ./records.sh            regenerate it
#     ./records.sh --check    fail if it's out of date with the Rust
cd ${0:A:h} || exit 1
cargo build -q --release -p equities-apple -p protogen || exit 1
out=Proto/equities/v1/records.proto
fresh=$(./target/release/records-proto target/release/libequities_apple.a) || exit 1
if [[ $1 == --check ]]; then
  [[ "$fresh" == "$(cat $out)" ]] || { echo "$out is out of date: run ./records.sh" >&2; exit 1 }
else
  print -r -- "$fresh" > $out
fi
