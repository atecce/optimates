#!/bin/zsh
# Compile the API's contract, Proto/equities/v1/equities.proto (the server
# at the root compiles the same file, build.rs), into Swift:
# Sources/Optimates/Generated, its messages (swift-protobuf). Commit them. The calls themselves are Series.swift's
# `Method`s, one per rpc of the .proto's service.
#
#     ./proto.sh
#
# (--keep, which Xcode Cloud passes, is the same: Proto/ is the contract.)
#
# The generator is built from the swift-protobuf Package.swift pins, the one
# the app links, so generated code and runtime always match. Needs protoc
# 3.15 or later (brew install protobuf).

# The directory this script is in.
cd ${0:A:h} || exit 1
# A Swift older than 6 (Xcode 15.4) builds the last swift-protobuf it can
# (Package.swift's OPTIMATES_SWIFT_5_10); the committed pins are the newest,
# so put them back afterwards.
if ! swift --version 2>/dev/null | grep -qE "Swift version ([6-9]|[1-9][0-9])\."; then
  export OPTIMATES_SWIFT_5_10=1
  resolved=(Package.resolved Optimates.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved)
  trap 'git checkout -q -- $resolved 2>/dev/null' EXIT
fi

# libprotoc 3.6.1 is too old for proto3 optional; versions since 3.21 are
# numbered 21, 22, ...
version=$(protoc --version 2>/dev/null | awk '{print $2}')
case $version in
  3.<0-14>.*|"") echo "protoc ${version:-missing}: needs 3.15 or later (brew install protobuf)" >&2; exit 1 ;;
esac

# The API, and the records it imports (records.proto, from the Rust).
protos=(equities/v1/equities.proto equities/v1/records.proto)

swift build -c release --product protoc-gen-swift -q || exit 1
bin=$(swift build -c release --show-bin-path)

out=Sources/Optimates/Generated
rm -rf $out && mkdir -p $out
protoc -I Proto \
  --plugin=protoc-gen-swift=$bin/protoc-gen-swift \
  --swift_out=$out --swift_opt=Visibility=Internal,FileNaming=DropPath \
  ${protos/#/Proto\/} || exit 1
ls $out
