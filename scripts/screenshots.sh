#!/usr/bin/env bash
# Drives the browser window through its wiring on the headless desktop and writes a picture after
# each step to target/screens/NN-<step>.png. The pictures are for looking at; the script itself
# fails when a step cannot be seen in the session file, when the browser does not quit, or when
# the browser or the engine wrote anything to standard error (kept in target/screens/browser.log).
# Usage: scripts/dev.sh cargo build -p browser-shell
#        scripts/dev.sh scripts/headless.sh scripts/screenshots.sh
#
# The fixture pages under tests/fixtures/pages put what was last done to them into their title.
# The browser saves titles, addresses and the active tab to the session file a second after they
# change, so that file tells whether a click, a key or a scroll arrived where it was meant to.
set -euo pipefail

repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
browser="$repository/target/debug/browser"
pages="file://$repository/tests/fixtures/pages"
screens="$repository/target/screens"
profile="$repository/target/screenshot-profile"
session="$profile/session.json"
log="$screens/browser.log"

# Every position below is a pixel of the 1440x900 window the design is drawn for.
expected_output=1440x900
input_of_page_one="454 250"
button_of_page_one="384 310"
middle_of_page="848 500"
second_tab_row="130 147"
wheel_steps=3

seconds_to_wait_for_a_step=20
seconds_to_wait_for_quit=10
seconds_to_wait_for_a_redraw=1
# sway drops what a new virtual keyboard or pointer sends in its first moments.
milliseconds_before_input=800

fail() {
  echo "scripts/screenshots.sh: $1" >&2
  exit 1
}

if [ "${BROWSER_OUTPUT:-}" != "$expected_output" ]; then
  fail "needs the headless desktop at $expected_output: scripts/dev.sh scripts/headless.sh scripts/screenshots.sh"
fi
[ -x "$browser" ] || fail "$browser is not built: scripts/dev.sh cargo build -p browser-shell"

# The session file as lines to match: "active <tab>", then "tab <id> <address> | <title>" for
# each tab in the sidebar's order.
session_facts() {
  python3 - "$session" <<'PYTHON'
import json, sys
workspace = json.load(open(sys.argv[1]))["workspaces"][0]
print("active", workspace["active_tab"])
for tab in workspace["tabs"]:
    print("tab", tab["id"], tab["url"], "|", tab["title"])
PYTHON
}

# Waits until a line of the session facts matches, which is how a step is known to be done.
await_session() {
  local step="$1" pattern="$2"
  local deadline=$((SECONDS + seconds_to_wait_for_a_step))
  # The file is replaced while the browser saves, so a read that fails is tried again.
  until session_facts 2>/dev/null | grep --quiet --extended-regexp -- "$pattern"; do
    if ((SECONDS > deadline)); then
      echo "the session file holds:" >&2
      session_facts >&2 || true
      fail "$step: no line of the session file matches '$pattern'"
    fi
    sleep 0.2
  done
}

shoot() {
  grim "$screens/$1.png"
  echo "wrote target/screens/$1.png"
}

start_browser() {
  BROWSER_PROFILE="$profile" BROWSER_THEME="$1" "$browser" 2>>"$log" &
  browser_pid=$!
}

stop_browser_left_running() {
  if [ -n "${browser_pid:-}" ]; then
    kill "$browser_pid" 2>/dev/null || true
  fi
}
trap stop_browser_left_running EXIT

keys() {
  wtype -s "$milliseconds_before_input" "$@"
}

pointer() {
  vpointer "$BROWSER_OUTPUT" wait "$milliseconds_before_input" "$@" wait 300
}

click() {
  pointer move "$1" "$2" wait 300 click
}

quit_browser() {
  keys -M ctrl -k q -m ctrl
  local deadline=$((SECONDS + seconds_to_wait_for_quit))
  while kill -0 "$browser_pid" 2>/dev/null; do
    ((SECONDS > deadline)) && fail "the browser still runs $seconds_to_wait_for_quit s after Ctrl+Q"
    sleep 0.2
  done
  local status=0
  wait "$browser_pid" || status=$?
  browser_pid=
  [ "$status" -eq 0 ] || fail "the browser ended with status $status after Ctrl+Q"
}

mkdir -p "$screens"
rm -f "$screens"/[0-9][0-9]-*.png "$log"
rm -rf "$profile"
mkdir -p "$profile"
cat >"$session" <<JSON
{
  "version": 1,
  "active_workspace": 0,
  "next_id": 4,
  "workspaces": [{
    "id": 0,
    "name": "Personal",
    "color": "violet",
    "active_tab": 1,
    "pinned": [],
    "tabs": [
      {"kind": "tab", "id": 1, "url": "$pages/one.html", "title": ""},
      {"kind": "tab", "id": 2, "url": "$pages/two.html", "title": ""},
      {"kind": "tab", "id": 3, "url": "$pages/three.html", "title": ""}
    ]
  }],
  "history": []
}
JSON

start_browser dark
await_session "start in dark" '^tab 1 .*/one\.html \| Fixture one \(dark\)$'
shoot 01-start-dark
quit_browser

start_browser light
await_session "start in light" '^tab 1 .*/one\.html \| Fixture one \(light\)$'
shoot 02-start-light
quit_browser

start_browser dark
await_session "start in dark again" '^tab 1 .*/one\.html \| Fixture one \(dark\)$'

click $input_of_page_one
keys hello
await_session "typing into the page's input" '^tab 1 .* \| typed: hello$'
shoot 03-typed-into-page

click $button_of_page_one
await_session "a click on the page's button" '^tab 1 .* \| clicked: 1$'
shoot 04-clicked-button

pointer move $middle_of_page wait 300 scroll "$wheel_steps"
await_session "a wheel scroll" '^tab 1 .* \| scrolled: [1-9][0-9]*$'
shoot 05-scrolled

# One call: between two calls the window is not the active one, as the keyboard goes with wtype.
keys -M ctrl -k l -m ctrl -s 500 "$pages/four.html" -s 500 -k Return
await_session "Ctrl+L, an address and Enter" '^tab 1 .*/four\.html \| Fixture four$'
shoot 06-typed-address

keys -M alt -k Left -m alt
await_session "back" '^tab 1 .*/one\.html \| '
shoot 07-back

# Escape and a click on the page have to close the address bar, also while the window is not
# the active one, as it is here once wtype has gone. No file tells what the bar shows, so the next
# Ctrl+L does: a bar that was closed starts again from the page's address, and what is typed at
# its end is still that page, while a bar left open would have kept "abc".
keys -M ctrl -k l -m ctrl -s 500 abc -s 500 -k Escape
sleep "$seconds_to_wait_for_a_redraw"
shoot 08-address-escaped
keys -M ctrl -k l -m ctrl -s 500 -k End "#escaped" -s 500 -k Return
await_session "Escape to close the address bar" '^tab 1 .*/one\.html#escaped \| '

keys -M ctrl -k l -m ctrl -s 500 abc
click $middle_of_page
sleep "$seconds_to_wait_for_a_redraw"
shoot 09-address-left-by-click
keys -M ctrl -k l -m ctrl -s 500 -k End "+clicked" -s 500 -k Return
await_session "a click on the page to close the address bar" '^tab 1 .*/one\.html#escaped\+clicked \| '

click $second_tab_row
await_session "a click on the second tab" '^active 2$'
await_session "the second tab's page to load" '^tab 2 .*/two\.html \| Fixture two$'
shoot 10-other-tab

quit_browser
facts_at_quit="$(session_facts)"
start_browser dark
# The restored tab loads the page it had, so nothing in the session file tells when it is done.
sleep 8
shoot 11-started-again
[ "$(session_facts)" = "$facts_at_quit" ] || {
  session_facts >&2
  fail "starting again changed the tabs or the active tab, which were: $facts_at_quit"
}

# The picture above cannot fail the script, this can: the restored window takes a key and loads
# a tab that had no page yet.
keys -M ctrl -k Tab -m ctrl
await_session "Ctrl+Tab after starting again" '^active 3$'
await_session "the third tab's page to load" '^tab 3 .*/three\.html \| Fixture three$'
shoot 12-next-tab
quit_browser

if [ -s "$log" ]; then
  cat "$log" >&2
  fail "the browser wrote the lines above to standard error"
fi
echo "all steps passed"
