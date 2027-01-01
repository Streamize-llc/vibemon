#!/bin/sh
# Run on an installed copy of the approved Developer ID candidate.
set -eu
app="${1:?Expected a signed .app}"
team="${2:?Expected the approved developer team ID}"
case "$team" in *[!A-Z0-9]*|'') exit 2;; esac
test "${#team}" -eq 10
main="$app/Contents/MacOS/vibemon-desktop"
relay="$app/Contents/MacOS/vibemon-relay"
terminal="$app/Contents/MacOS/vibemon-terminal"
for file in "$app" "$main" "$relay" "$terminal"; do
  /usr/bin/codesign --verify --strict --verbose=2 "$file"
  info=$(/usr/bin/codesign -d --verbose=4 "$file" 2>&1)
  printf '%s\n' "$info" | grep -Fqx "TeamIdentifier=$team"
  printf '%s\n' "$info" | grep -q '^Authority=Developer ID Application:'
  printf '%s\n' "$info" | grep -q '^Timestamp='
  printf '%s\n' "$info" | grep -Eq 'flags=.*runtime'
done
/usr/bin/xcrun stapler validate "$app"
/usr/sbin/spctl --assess --type execute --verbose=4 "$app"
/usr/bin/shasum -a 256 "$main" "$relay" "$terminal"
node tests/platform/smoke.mjs "$main"
