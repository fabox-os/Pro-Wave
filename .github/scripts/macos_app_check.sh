#!/bin/bash
# Builds "Pro Wave.app", launches it with `open` as the Finder does, and checks that it stays
# up, puts a window on screen and has its menus in the system menu bar. The app checks the
# menu bar from inside (PROWAVE_MENU_REPORT, see crates/prowave-studio/src/menu_report.rs);
# reading it from outside with osascript needs a permission a runner may not give.
# It does so for the egui app (prowave-app) and the GPUI one (prowave-gpui). Only the egui app
# hands out a picture of its own window; screen.png is the screen's for both.
# GitHub's macOS runners are virtual machines on Apple hardware: this shows nothing about
# sound, latency or any particular Mac.
#
# usage: macos_app_check.sh <output folder> [prowave-app|prowave-gpui]
set -euo pipefail

mkdir -p "${1:?usage: macos_app_check.sh <output folder>}"
out="$(cd "$1" && pwd)"
app="dist/Pro Wave.app"
report="$out/menu-report.txt"
package="${2:-prowave-app}"
case "$package" in
  prowave-app) program=prowave ;;
  prowave-gpui) program=prowave-gpui ;;
  *) echo "::error::unknown package $package"; exit 2 ;;
esac

cargo build --release -p "$package"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp dist/macos/prowave.icns "$app/Contents/Resources/prowave.icns"
cp "target/release/$program" "$app/Contents/MacOS/prowave"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Pro Wave</string>
  <key>CFBundleIdentifier</key><string>studio.prowave.app</string>
  <key>CFBundleExecutable</key><string>prowave</string>
  <key>CFBundleIconFile</key><string>prowave</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Pro Wave records audio from your inputs.</string>
</dict>
</plist>
PLIST
codesign --force --deep --sign - "$app"

# The program itself, not the copies of it that list plug-ins (those have arguments).
running() { pgrep -f 'Pro Wave\.app/Contents/MacOS/prowave$' | head -1; }

fail() {
  for log in "$report" "$out/stdout.log" "$out/stderr.log"; do
    echo "----- $log"
    cat "$log" 2>/dev/null || echo "(none)"
  done
  cp ~/Library/Logs/DiagnosticReports/prowave* "$out/" 2>/dev/null || true
  echo "::error::$*"
  exit 1
}

sw_vers
open -n --env PROWAVE_MENU_REPORT="$report" \
  --stdout "$out/stdout.log" --stderr "$out/stderr.log" "$app" || fail "open refused the app"

pid=""
for _ in $(seq 1 180); do
  if now="$(running)" && [ -n "$now" ]; then
    pid="$now"
  elif [ -n "$pid" ]; then
    sleep 5 # let a crash report be written
    fail "the app ended before it finished its check"
  fi
  grep -q '^result:' "$report" 2>/dev/null && break
  sleep 1
done
[ -n "$pid" ] || fail "the app never started"
grep -q '^result:' "$report" 2>/dev/null || fail "the app's check did not finish in 180 s"
cat "$report"

sleep 10
[ "$(running)" = "$pid" ] || fail "the app did not stay up"
echo "still running after its check (pid $pid)"

cat > "$out/windows.swift" <<'SWIFT'
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID)
var found = 0
for window in (all as? [[String: Any]]) ?? [] {
    guard window[kCGWindowOwnerPID as String] as? Int == pid,
          let box = window[kCGWindowBounds as String] as? [String: Double] else { continue }
    print("window on screen: layer \(window[kCGWindowLayer as String] ?? "?"), \(box)")
    if window[kCGWindowLayer as String] as? Int == 0, box["Width"]! >= 600, box["Height"]! >= 400 {
        found += 1
    }
}
if found == 0 { fatalError("no window of the app is on screen") }
SWIFT
swift "$out/windows.swift" "$pid" || fail "no window on screen"

screencapture -x "$out/screen.png" || echo "::warning::screencapture was not allowed"

query="tell application \"System Events\" to get name of every menu bar item of menu bar 1 of (first process whose unix id is $pid)"
if names="$(perl -e 'alarm 60; exec @ARGV' osascript -e "$query" 2>"$out/osascript.err")"; then
  echo "system menu bar, read through accessibility: $names"
  for menu in "Pro Wave" File Edit Track Navigate Record Mix View Window Help; do
    case ", $names," in
      *", $menu,"*) ;;
      *) fail "the system menu bar has no $menu menu: $names" ;;
    esac
  done
else
  echo "::warning title=Menu bar not read from outside::$(tr '\n' ' ' < "$out/osascript.err")"
fi

kill "$pid"
grep -qx 'result: ok' "$report" || fail "$(grep '^result:' "$report")"
if [ "$package" = prowave-app ]; then
  test -s "$out/menu-report.png" || fail "no picture of the window"
fi
echo "::notice title=macOS app ($package)::launched, window on screen, menus in the system menu bar"
