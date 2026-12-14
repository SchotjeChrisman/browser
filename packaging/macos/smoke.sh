#!/usr/bin/env bash
# Starts the built app on the fixture session, with its pages served from this machine, checks
# that it is still running after a while, and takes a screenshot of the screen. Runs on macOS.
#
# Usage: packaging/macos/smoke.sh <Browser.app> <screenshot.png>
set -euo pipefail

app="$1"
screenshot="$2"
repository="$(cd "$(dirname "$0")/../.." && pwd)"
pages_port=8000
startup_wait=15
work="$(mktemp -d)"

python3 -m http.server "$pages_port" --bind 127.0.0.1 \
  --directory "$repository/tests/fixtures/pages" >/dev/null 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null; rm -rf "$work"' EXIT

mkdir "$work/profile"
sed "s#@pages@#http://127.0.0.1:$pages_port#g" "$repository/tests/fixtures/session.json" \
  > "$work/profile/session.json"

BROWSER_PROFILE="$work/profile" "$app/Contents/MacOS/browser" >"$work/browser.log" 2>&1 &
browser=$!
sleep "$startup_wait"

if ! kill -0 "$browser" 2>/dev/null; then
  echo "smoke: the browser exited within $startup_wait seconds" >&2
  cat "$work/browser.log" >&2
  exit 1
fi
# Without the screen recording permission screencapture fails or sees only the desktop; that
# is reported, and the run still counts on the browser having stayed up.
if ! screencapture -x "$screenshot"; then
  echo "smoke: screencapture made no screenshot" >&2
fi
kill "$browser"
wait "$browser" || true
echo "smoke: the browser's output:"
cat "$work/browser.log"
