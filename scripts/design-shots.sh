#!/usr/bin/env bash
# Takes the four screens of the design from the real window, in both themes, for comparing with
# the pictures the design generator (browser_design.py) writes: target/design/screen-N-THEME.png
# beside the generator's screen-N-THEME.png.
#   1 the main window              3 the command bar with "serv" typed
#   2 the workspace switcher       4 the menu of the tab group "Browser research"
# Usage: scripts/dev.sh cargo build -p browser-shell
#        scripts/dev.sh scripts/headless.sh scripts/design-shots.sh
#
# The session is tests/fixtures/design/session.json: the workspaces, groups and tabs the design
# draws. Its sites do not exist. scripts/fixture-sites.py answers for them from
# tests/fixtures/design/pages, and the browser reaches nothing else.
#
# The script fails when a page does not load, when the window's corners are not round, when an
# overlay is not where the design has it, when the browser does not quit, or when it wrote
# anything to standard error.
set -euo pipefail

repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
browser="$repository/target/debug/browser"
fixture="$repository/tests/fixtures/design"
shots="$repository/target/design"
# What the run needs and nobody looks at afterwards: the profile and the sites' certificate.
run="$repository/target/design-run"
profile="$run/profile"
session="$profile/session.json"
log="$shots/browser.log"

sites_port=49152
sites_proxy="http://127.0.0.1:$sites_port"
# The sites of the two pages that load: the tab on screen of each workspace.
https_sites="DNS:git.example,DNS:tracker.example"
certificate="$run/sites.crt"
certificate_key="$run/sites.key"
# Where the container's TLS library looks for what it trusts besides the public authorities.
trusted_certificates=/etc/ca-certificates/trust-source/anchors

title_of_personal_page="Pull requests · example/browser"
title_of_work_page="BRW-128 Sidebar tab groups"

# Every position below is a pixel of the 1440x900 window the design is drawn for.
expected_output=1440x900
# Where the pointer waits, on nothing that looks different under it.
empty_part_of_page="1000 800"
workspace_label="60 106"
browser_research_header="130 385"
# Outside the round corner of the window, and inside the window beside it.
outside_window_corner="0 0"
inside_window_corner="6 6"
# One pixel inside each overlay, in the padding between its border and its rows.
inside_workspace_switcher="15 800"
inside_command_bar="384 300"
inside_group_menu="243 500"

seconds_to_wait_for_a_step=20
seconds_to_wait_for_quit=10
seconds_to_wait_for_a_redraw=1
# sway drops what a new virtual keyboard or pointer sends in its first moments.
milliseconds_before_input=800

fail() {
  echo "scripts/design-shots.sh: $1" >&2
  exit 1
}

if [ "${BROWSER_OUTPUT:-}" != "$expected_output" ]; then
  fail "needs the headless desktop at $expected_output: scripts/dev.sh scripts/headless.sh scripts/design-shots.sh"
fi
[ -x "$browser" ] || fail "$browser is not built: scripts/dev.sh cargo build -p browser-shell"
# The script adds a certificate to what the machine trusts, which only a container that is thrown
# away afterwards may be made to do.
[ -e /run/.containerenv ] || fail "runs only inside the dev container"

# A certificate for the fixture sites, made for this run and trusted by this container only,
# which is gone when the command ends. Without it the pages would not load: the browser has no
# way past a certificate it does not trust.
trust_fixture_sites() {
  openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj "/CN=browser design fixtures" \
    -addext "subjectAltName=$https_sites" -keyout "$certificate_key" -out "$certificate" 2>/dev/null ||
    fail "could not make a certificate for the fixture sites"
  cp "$certificate" "$trusted_certificates/browser-design-fixtures.crt"
}

start_fixture_sites() {
  python3 "$repository/scripts/fixture-sites.py" "$sites_port" "$fixture/pages" "$certificate" "$certificate_key" &
  sites_pid=$!
}

start_browser() {
  http_proxy="$sites_proxy" https_proxy="$sites_proxy" \
    BROWSER_PROFILE="$profile" BROWSER_THEME="$1" "$browser" 2>>"$log" &
  browser_pid=$!
}

stop_what_is_left_running() {
  local pid
  for pid in "${browser_pid:-}" "${sites_pid:-}"; do
    if [ -n "$pid" ]; then
      kill "$pid" 2>/dev/null || true
    fi
  done
}
trap stop_what_is_left_running EXIT

keys() {
  wtype -s "$milliseconds_before_input" "$@"
}

pointer() {
  vpointer "$BROWSER_OUTPUT" wait "$milliseconds_before_input" "$@" wait 300
}

# The fixture session names no title for the two pages that load, so a title in the session
# file, which the browser saves a second after a change, is a page that has loaded.
await_page() {
  local title="$1"
  local deadline=$((SECONDS + seconds_to_wait_for_a_step))
  until grep --quiet --fixed-strings -- "\"$title\"" "$session" 2>/dev/null; do
    ((SECONDS > deadline)) && fail "the page \"$title\" did not load"
    sleep 0.2
  done
  sleep "$seconds_to_wait_for_a_redraw"
}

# The colour of the screen's pixel at X Y, as RRGGBB.
color_at() {
  grim -g "$1,$2 1x1" -t ppm - | tail --bytes 3 | od --address-radix n --format x1 | tr -d ' \n'
}

# The window stands free on this desktop, so its corners are round: outside them is not the
# window's background.
expect_round_corners() {
  local outside inside
  # shellcheck disable=SC2086 # a position is two numbers
  outside="$(color_at $outside_window_corner)"
  # shellcheck disable=SC2086
  inside="$(color_at $inside_window_corner)"
  [ "$outside" != "$inside" ] || fail "the window's corner is square: the pixel outside it is the window's $inside"
}

# An overlay that is open where the design has it shows its background at the pixel named for it.
expect_overlay() {
  local name="$1" x="$2" y="$3" theme="$4" expected found
  case "$theme" in
    dark) expected=2a2a2e ;;
    light) expected=ffffff ;;
  esac
  found="$(color_at "$x" "$y")"
  [ "$found" = "$expected" ] || fail "$name ($theme): the pixel $x $y is $found, not the popover's $expected"
}

shoot() {
  grim "$shots/$1.png"
  echo "wrote target/design/$1.png"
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

take_screens() {
  local theme="$1"
  rm -rf "${profile:?}"
  mkdir -p "$profile"
  cp "$fixture/session.json" "$session"
  start_browser "$theme"
  await_page "$title_of_personal_page"
  # shellcheck disable=SC2086 # a position is two numbers
  pointer move $empty_part_of_page
  expect_round_corners
  shoot "screen-1-$theme"

  # Keys that belong together go in one call: between two calls the window is not the active one.
  keys -M ctrl -k t -m ctrl -s 500 serv
  sleep "$seconds_to_wait_for_a_redraw"
  # shellcheck disable=SC2086
  expect_overlay "the command bar" $inside_command_bar "$theme"
  shoot "screen-3-$theme"
  keys -k Escape

  # shellcheck disable=SC2086
  pointer move $browser_research_header wait 300 rightclick
  sleep "$seconds_to_wait_for_a_redraw"
  # shellcheck disable=SC2086
  expect_overlay "the tab group menu" $inside_group_menu "$theme"
  shoot "screen-4-$theme"

  keys -k Escape -s 300 -M ctrl -k 2 -m ctrl
  await_page "$title_of_work_page"
  # shellcheck disable=SC2086
  pointer move $workspace_label wait 300 click
  sleep "$seconds_to_wait_for_a_redraw"
  # shellcheck disable=SC2086
  expect_overlay "the workspace switcher" $inside_workspace_switcher "$theme"
  shoot "screen-2-$theme"
  keys -k Escape
  quit_browser
}

# The design draws a window that stands free, with round corners. On this desktop a window is
# tiled, and drawn with square ones, unless it is told to float.
swaymsg --quiet 'default_floating_border none'
swaymsg --quiet 'for_window [title=".*"] floating enable'

mkdir -p "$shots" "$run"
rm -f "${shots:?}"/screen-[1-4]-*.png "${log:?}"
trust_fixture_sites
start_fixture_sites

take_screens dark
take_screens light

if [ -s "$log" ]; then
  cat "$log" >&2
  fail "the browser wrote the lines above to standard error"
fi
rm -r "${run:?}"
echo "all design shots taken"
