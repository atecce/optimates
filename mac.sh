#!/bin/zsh
# Build the app for this Mac and open it: a release build wrapped in a
# minimal Optimates.app under .build/, since SwiftData needs a bundle.
#
#     ./mac.sh
cd ${0:A:h} || exit 1
# A Swift older than 6 (Xcode 15.4) builds the last swift-protobuf it can
# (Package.swift's OPTIMATES_SWIFT_5_10); the committed pins are the newest,
# so put them back afterwards.
if ! swift --version 2>/dev/null | grep -qE "Swift version ([6-9]|[1-9][0-9])\."; then
  export OPTIMATES_SWIFT_5_10=1
  resolved=(Package.resolved Optimates.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved)
  trap 'git checkout -q -- $resolved 2>/dev/null' EXIT
fi
swift build -c release || exit 1
app=.build/Optimates.app
rm -rf $app && mkdir -p $app/Contents/MacOS
cp "$(swift build -c release --show-bin-path)/Optimates" $app/Contents/MacOS/
cat > $app/Contents/Info.plist <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Optimates</string>
<key>CFBundleIdentifier</key><string>pub.atec.optimates.mac</string>
<key>CFBundleExecutable</key><string>Optimates</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
pkill -x Optimates
open $app
