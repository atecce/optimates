#!/bin/zsh
# Checks Optimates.xcodeproj against what Xcode Cloud will find wrong and a
# Swift Package build won't: every Swift file in Sources/Optimates is in the
# project's build (SPM builds a folder, the project only what it lists),
# and no object ID is defined twice (the project is hand-edited, and a
# reused ID makes Xcode refuse to open it).
#
#     ./xcodeproj-check.sh       (mac.sh runs it first)
cd ${0:A:h} || exit 1
p=Optimates.xcodeproj/project.pbxproj
bad=0
for f in Sources/Optimates/**/*.swift(N); do
  n=${f:t}
  grep -q "/\* $n in Sources \*/ = {isa = PBXBuildFile" $p || { echo "$p: $n isn't built (no PBXBuildFile)" >&2; bad=1 }
done
dups=$(grep -oE '^\s*[0-9A-F]{24} (/\*[^*]*\*/ )?= \{' $p | grep -oE '[0-9A-F]{24}' | sort | uniq -d)
[ -n "$dups" ] && { echo "$p: IDs defined twice: ${dups//$'\n'/ }" >&2; bad=1 }
exit $bad
