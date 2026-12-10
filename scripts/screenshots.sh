#!/usr/bin/env bash
# Drives the browser window through its wiring on the headless desktop and writes a picture after
# each step to target/screens/NN-<step>.png. The pictures are for looking at; the script itself
# fails when a step cannot be seen in the session file or in the pixels of the window, when the
# browser does not quit, or when the browser or the engine wrote anything to standard error (kept
# in target/screens/browser.log).
# Usage: scripts/dev.sh cargo build -p browser-shell
#        scripts/dev.sh scripts/headless.sh scripts/screenshots.sh
#
# The fixture pages under tests/fixtures/pages put what was last done to them into their title.
# The browser saves titles, addresses, the entries of each workspace and what is on screen to the
# session file a second after they change, so that file tells whether a click, a key or a scroll
# arrived where it was meant to. What the session file does not hold, such as a notice in the
# page's card, is read from the pixels.
set -euo pipefail

repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
browser="$repository/target/debug/browser"
fixture_pages="$repository/tests/fixtures/pages"
pages="file://$fixture_pages"
fixture_session="$repository/tests/fixtures/session.json"
screens="$repository/target/screens"
profile="$repository/target/screenshot-profile"
session="$profile/session.json"
log="$screens/browser.log"

# Nothing listens on this port until the script starts its own server there. WebKit refuses the
# ports of well-known services before it tries them, so the port is not one of those.
local_port=49151
local_pages="127.0.0.1:$local_port"
proxy_that_is_not_there="http://127.0.0.1:1"

# Every position below is a pixel of the 1440x900 window the design is drawn for.
expected_output=1440x900
input_of_page_one="454 250"
button_of_page_one="384 310"
middle_of_page="848 500"
wheel_steps=3

# The sidebar of tests/fixtures/session.json as it starts: rows are 34 high, 38 apart.
sidebar_toggle="24 26"
sidebar_toggle_on_strip="24 17"
reload_button="244 26"
reading_group_header="130 347"
first_tab_row="130 494"
second_tab_row="130 532"
third_tab_row="130 570"
close_button_of_third_tab_row="238 570"
# Where that button is drawn: X Y WIDTH HEIGHT.
room_of_close_button_of_third_tab_row="230 562 16 16"
# One row further up than at the start, once the third tab is closed.
later_group_header="130 571"
first_spare_tab_row="130 610"
middle_of_tab_list="130 700"
# Where the last row of the list is once the list is scrolled to its end.
last_tab_row_at_list_end="130 835"
wheel_steps_to_list_end=30
second_workspace_dot="53 874"
first_workspace_dot="27 874"
new_workspace_button="80 874"
# Around the middle of the page's card, where a notice stands and the fixture pages are empty.
notice_area="648 400 400 130"

# The overlays. The rows of the lists they stand over are those of the session as the steps
# before have left it; where a step moves them, it says so.
workspace_label="60 106"
# On the button of page one, left of the command bar and above the menus: a press outside each.
button_of_page_one_beside_overlays="330 310"
# The switcher ends above the bottom bar, so its last rows keep their place and the rows of the
# workspaces go up from there, 38 apart.
new_workspace_item="100 795"
edit_workspaces_item="100 829"
first_of_three_workspace_rows="100 672"
delete_button_of_third_of_four_editing_rows="220 790"
# The menu of the group Reading while its header is at $reading_group_header.
rose_swatch="335 419"
move_group_item="300 503"
first_workspace_of_submenu="590 503"
pin_group_item="300 537"
copy_links_item="300 571"
# Once Reading is pinned its header is 55 further up, and its menu with it.
pinned_reading_group_header="130 292"
unpin_group_item="300 482"
# Once Reading has left the workspace the group Later is three rows and a card's edge further up.
later_group_header_without_reading="130 423"
ungroup_item_of_later="300 692"
# The group Tools is the first entry, so its header and menu never move.
tools_group_header="130 142"
new_tab_item_of_tools="300 264"
close_group_item_of_tools="300 445"
# The "New Tab" row once Tools is closed and one pinned tab is left above it.
new_tab_row_below_one_pinned_tab="130 196"
# The last row of the command bar's list while the list is scrolled to its end.
last_result_at_list_end="720 702"
# The header of Reading in the workspace Work, below a pinned tab and the "New Tab" row, and
# its menu.
reading_group_header_in_work="130 235"
move_group_item_in_work="300 391"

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

# The session file as lines to match. For each workspace in the bottom bar's order:
#   workspace <id> <name> <colour>[ on screen]
#   active <tab>                               for the workspace on screen only
#   entries <id>: <pinned> | <ordinary>        a tab is its id, an open group g<id>[<tabs>],
#                                              a collapsed one g<id>(<tabs>)
#   group <id> <name> <colour>                 for each group in the sidebar's order
#   tab <id> <address> | <title>               for each tab in the sidebar's order
# and before them one line with the ids of the workspaces: workspaces <id> <id> ...
session_facts() {
  python3 - "$session" <<'PYTHON'
import json, sys
session = json.load(open(sys.argv[1]))

def listed(entry):
    if entry["kind"] == "tab":
        return str(entry["id"])
    tabs = " ".join(str(tab["id"]) for tab in entry["tabs"])
    return f'g{entry["id"]}({tabs})' if entry["is_collapsed"] else f'g{entry["id"]}[{tabs}]'

print("workspaces", *(workspace["id"] for workspace in session["workspaces"]))
for workspace in session["workspaces"]:
    is_on_screen = workspace["id"] == session["active_workspace"]
    on_screen = " on screen" if is_on_screen else ""
    print(f'workspace {workspace["id"]} {workspace["name"]} {workspace["color"]}{on_screen}')
    if is_on_screen:
        print("active", workspace["active_tab"])
    pinned, ordinary = workspace["pinned"], workspace["tabs"]
    print(f'entries {workspace["id"]}:', *map(listed, pinned), "|", *map(listed, ordinary))
    for entry in pinned + ordinary:
        if entry["kind"] == "group":
            print("group", entry["id"], entry["name"], entry["color"])
        for tab in [entry] if entry["kind"] == "tab" else entry["tabs"]:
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

# How many colours the rectangle X Y WIDTH HEIGHT of the screen holds.
count_colors() {
  local x="$1" y="$2" width="$3" height="$4"
  grim -g "$x,$y ${width}x$height" -t ppm - | python3 -c '
import sys
width, height = int(sys.argv[1]), int(sys.argv[2])
# The pixels are the end of the picture, three bytes each, after a header of no fixed length.
pixels = sys.stdin.buffer.read()[-width * height * 3:]
print(len({pixels[start:start + 3] for start in range(0, len(pixels), 3)}))
' "$width" "$height"
}

# Waits until the page's card shows a notice ("shown") or none ("gone"). A notice is text in the
# middle of the card, where an empty card, a fixture page and WebKit's own error page, which
# writes at the top, are of one colour.
await_notice() {
  local step="$1" expected="$2" colors
  local deadline=$((SECONDS + seconds_to_wait_for_a_step))
  while true; do
    # shellcheck disable=SC2086 # the area is four numbers
    colors="$(count_colors $notice_area)"
    case "$expected" in
      shown) ((colors > 1)) && return ;;
      gone) ((colors == 1)) && return ;;
    esac
    if ((SECONDS > deadline)); then
      fail "$step: the notice in the page's card is not $expected ($colors colours where it stands)"
    fi
    sleep 0.2
  done
}

shoot() {
  grim "$screens/$1.png"
  echo "wrote target/screens/$1.png"
}

# The engine is told of a proxy where nothing listens, for every address but those of this
# machine. So no step fetches anything from outside: a load that would fails at once.
start_browser() {
  http_proxy="$proxy_that_is_not_there" https_proxy="$proxy_that_is_not_there" no_proxy=127.0.0.1 \
    BROWSER_PROFILE="$profile" BROWSER_THEME="$1" "$browser" 2>>"$log" &
  browser_pid=$!
}

start_local_pages() {
  python3 -m http.server --bind 127.0.0.1 --directory "$fixture_pages" "$local_port" >/dev/null 2>&1 &
  local_pages_pid=$!
}

stop_what_is_left_running() {
  local pid
  for pid in "${browser_pid:-}" "${local_pages_pid:-}"; do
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

click() {
  pointer move "$1" "$2" wait 300 click
}

# Ctrl+L, the text and Enter. One call: between two calls the window is not the active one, as
# the keyboard goes with wtype.
go_to() {
  keys -M ctrl -k l -m ctrl -s 500 "$1" -s 500 -k Return
}

# As go_to, with the text typed at the end of what the address bar holds when it opens.
type_at_end_of_address() {
  keys -M ctrl -k l -m ctrl -s 500 -k End "$1" -s 500 -k Return
}

right_click() {
  pointer move "$1" "$2" wait 300 rightclick
}

# Ctrl+T, the text and Enter, which runs the row the command bar has selected for the text.
run_in_command_bar() {
  keys -M ctrl -k t -m ctrl -s 500 "$1" -s 500 -k Return
}

# The id of the first tab whose line of the session facts matches.
tab_matching() {
  session_facts | grep --extended-regexp -- "^tab [0-9]+ .*$1" | awk 'NR == 1 { print $2 }'
}

# One more letter into the input of page one, which the page reports in its title. The input has
# the page's focus all through the overlay steps, so the letter arrives only if the keyboard is
# the page's again, and the title holds what the page was sent meanwhile: a key it got while an
# overlay was open would be in it, and a click it got would have taken the focus off the input.
typed_into_page=""
type_into_page() {
  typed_into_page+="x"
  keys x
  await_session "$1" "^tab 1 .* \| typed: $typed_into_page\$"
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
rm -f "${screens:?}"/[0-9][0-9]-*.png "${log:?}"
rm -rf "${profile:?}"
mkdir -p "$profile"
sed "s#@pages@#$pages#g" "$fixture_session" >"$session"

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

go_to "$pages/four.html"
await_session "Ctrl+L, an address and Enter" '^tab 1 .*/four\.html \| Fixture four$'
shoot 06-typed-address

keys -M alt -k Left -m alt
await_session "back" '^tab 1 .*/one\.html \| '
shoot 07-back

# The address bar stays open while the window is not the active one, as it is here once wtype
# has gone: the picture shows the search icon, the typed text and the caret.
keys -M ctrl -k l -m ctrl -s 500 abc
sleep "$seconds_to_wait_for_a_redraw"
shoot 08-address-open

# Escape and a click on the page have to close the address bar. No file tells what the bar shows,
# so the next Ctrl+L does: a bar that was closed starts again from the page's address, and what
# is typed at its end is still that page, while a bar left open would have kept "abc".
keys -k Escape
sleep "$seconds_to_wait_for_a_redraw"
shoot 09-address-escaped
type_at_end_of_address "#escaped"
await_session "Escape to close the address bar" '^tab 1 .*/one\.html#escaped \| '

keys -M ctrl -k l -m ctrl -s 500 abc
click $middle_of_page
sleep "$seconds_to_wait_for_a_redraw"
shoot 10-address-left-by-click
type_at_end_of_address "+clicked"
await_session "a click on the page to close the address bar" '^tab 1 .*/one\.html#escaped\+clicked \| '

# A click on the sidebar closes the address bar too: on a tab's row, where the text typed was
# for the tab before, and on a button of the toolbar.
keys -M ctrl -k l -m ctrl -s 500 abc
click $second_tab_row
await_session "a click on the second tab" '^active 2$'
await_session "the second tab's page to load" '^tab 2 .*/two\.html \| Fixture two$'
shoot 11-other-tab-while-editing
type_at_end_of_address "#row"
await_session "a click on a tab's row to close the address bar" '^tab 2 .*/two\.html#row \| '

keys -M ctrl -k l -m ctrl -s 500 abc
click $reload_button
type_at_end_of_address "+reload"
await_session "a click on reload to close the address bar" '^tab 2 .*/two\.html#row\+reload \| '

# While the pointer is elsewhere a row keeps no room for a close button: its long title runs on
# to where the button would be.
# shellcheck disable=SC2086 # the area is four numbers
if [ "$(count_colors $room_of_close_button_of_third_tab_row)" -eq 1 ]; then
  fail "the third tab's title stops short of the row's end while the pointer is elsewhere"
fi

# The close button shows on the row under the pointer, and closes that tab without showing it.
pointer move $third_tab_row wait 500
shoot 12-close-button-under-pointer
click $close_button_of_third_tab_row
await_session "a click on a row's close button" '^entries 0: .* 1 2 g30\('
await_session "the tab on screen to stay" '^active 2$'
shoot 13-closed-by-button

pointer move $first_spare_tab_row wait 300 middleclick
await_session "a middle click on a row" '^entries 0: .* g30\(31 32 33 34\) 42 '
await_session "the tab on screen to stay" '^active 2$'
shoot 14-closed-by-middle-click

click $reading_group_header
await_session "a click on an open group's header" '^entries 0: .* g20\(21 22 23\) '
shoot 15-group-collapsed
click $reading_group_header
await_session "a click on a collapsed group's header" '^entries 0: .* g20\[21 22 23\] '

click $later_group_header
await_session "a click on the header of the group that starts collapsed" '^entries 0: .* g30\[31 32 33 34\] '
shoot 16-group-expanded
# A right click opens the group's menu and leaves the group as it is, and the click after it,
# beside the menu, only closes the menu. Had either of them collapsed the group, the last click
# would open it again.
right_click $later_group_header
click $later_group_header
click $later_group_header
await_session "a right click and a press beside the menu to leave the group open" '^entries 0: .* g30\(31 32 33 34\) '

# The list is longer than its room. Only once it is scrolled to its end is its last row where
# the click goes.
pointer move $middle_of_tab_list wait 300 scroll "$wheel_steps_to_list_end"
click $last_tab_row_at_list_end
await_session "a click on the last row of the scrolled list" '^active 52$'
await_session "the last tab's page to load" '^tab 52 .*/width\.html \| width: 1168$'
shoot 17-list-scrolled

click $second_workspace_dot
await_session "a click on the second workspace's dot" '^workspace 5 Work teal on screen$'
await_session "the other workspace's page to load" '^tab 6 .*/four\.html \| Fixture four$'
shoot 18-other-workspace

click $new_workspace_button
await_session "a click on the plus of the bottom bar" '^workspace [0-9]+ Workspace 3 orange on screen$'
shoot 19-new-workspace

click $first_workspace_dot
await_session "a click on the first workspace's dot" '^workspace 0 Personal violet on screen$'
await_session "the first workspace to show the tab it had" '^active 52$'

# The page on screen tells its width, which is the card's: 1168 beside the sidebar, 1424 alone.
click $sidebar_toggle
await_session "a click on the sidebar's toggle" '^tab 52 .* \| width: 1424$'
shoot 20-sidebar-hidden
keys -M ctrl -M shift -k b -m shift -m ctrl
await_session "Ctrl+Shift+B to bring the sidebar back" '^tab 52 .* \| width: 1168$'
click $sidebar_toggle
await_session "a second click on the sidebar's toggle" '^tab 52 .* \| width: 1424$'
click $sidebar_toggle_on_strip
await_session "a click on the toggle in the window's strip" '^tab 52 .* \| width: 1168$'
shoot 21-sidebar-shown-again

# A load that fails: nothing listens on the port. The notice stays through a reload that fails
# again, and goes with a reload that works, here once the pages are served on that port.
click $first_tab_row
await_session "a click on the first tab" '^active 1$'
go_to "http://$local_pages/two.html"
await_session "an address nothing answers at" "^tab 1 http://$local_pages/two\.html \| \$"
await_notice "a load that failed" shown
shoot 22-load-failed
keys -M ctrl -k r -m ctrl
sleep "$seconds_to_wait_for_a_redraw"
await_notice "a reload that failed again" shown
start_local_pages
sleep "$seconds_to_wait_for_a_redraw"
keys -M ctrl -k r -m ctrl
await_session "a reload that works" "^tab 1 http://$local_pages/two\.html \| Fixture two\$"
await_notice "a reload that works" gone
shoot 23-loaded-by-reload

# The server speaks no TLS, so the secure address fails: no lock, and no way on but to reload.
# Another address takes the notice away.
go_to "https://$local_pages/two.html"
await_session "a secure address that fails" "^tab 1 https://$local_pages/two\.html \| \$"
await_notice "a secure load that failed" shown
shoot 24-secure-load-failed
go_to "$pages/four.html"
await_session "another address after a failed load" '^tab 1 .*/four\.html \| Fixture four$'
await_notice "another address after a failed load" gone
shoot 25-new-address-after-failure

# A page whose process died reads the same way, and a reload brings it back.
pkill -x WPEWebProcess
await_notice "a page that stopped working" shown
shoot 26-page-stopped
keys -M ctrl -k r -m ctrl
await_notice "a reload of a page that stopped working" gone

quit_browser
facts_at_quit="$(session_facts)"
start_browser dark
# The restored tab loads the page it had, so nothing in the session file tells when it is done.
sleep 8
shoot 27-started-again
[ "$(session_facts)" = "$facts_at_quit" ] || {
  session_facts >&2
  fail "starting again changed the workspaces, their entries or what is on screen, which were: $facts_at_quit"
}

# The picture above cannot fail the script, this can: the restored window takes a key and loads
# a tab that had no page yet.
keys -M ctrl -k Tab -m ctrl
await_session "Ctrl+Tab after starting again" '^active 2$'
await_session "the second tab's page to load" '^tab 2 .*/two\.html#row\+reload \| Fixture two$'
shoot 28-next-tab

# The overlays. Page one comes on screen with the focus in its input, for type_into_page.
click $first_tab_row
await_session "a click on the first tab" '^active 1$'
go_to "$pages/one.html"
await_session "page one for the overlay steps" '^tab 1 .*/one\.html \| Fixture one \(dark\)$'
click $input_of_page_one
type_into_page "typing into the page before an overlay opens"

# The workspace switcher. A key pressed while it is open is not the page's, Escape closes it,
# and so does a press outside it, which the button under the pointer never hears.
click $workspace_label
sleep "$seconds_to_wait_for_a_redraw"
shoot 29-workspace-switcher
keys q -k Escape
type_into_page "Escape to close the workspace switcher"
click $workspace_label
click $button_of_page_one_beside_overlays
type_into_page "a press outside the workspace switcher"

click $workspace_label
keys -k Down -s 300 -k Return
await_session "down and Enter in the workspace switcher" '^workspace 5 Work teal on screen$'
click $workspace_label
click $first_of_three_workspace_rows
await_session "a click on a row of the workspace switcher" '^workspace 0 Personal violet on screen$'
click $workspace_label
click $new_workspace_item
await_session "New workspace in the switcher" '^workspace [0-9]+ Workspace 4 violet on screen$'

# Editing starts in the name of the workspace on screen. Enter on an empty name changes nothing
# and leaves the field open for the name typed next.
click $workspace_label
click $edit_workspaces_item
keys -k BackSpace -k Return -s 300 Renamed -k Return
await_session "a new name in the workspace switcher" '^workspace [0-9]+ Renamed violet on screen$'
shoot 30-workspaces-edited
click $delete_button_of_third_of_four_editing_rows
await_session "the delete button of a workspace" '^workspaces 0 5 [0-9]+$'
await_session "the other workspaces to stay as they were" '^workspace [0-9]+ Renamed violet on screen$'
sleep "$seconds_to_wait_for_a_redraw"
shoot 31-workspace-deleted
keys -k Escape

# Ctrl with a digit switches workspace, and closes the switcher when it is open.
keys -M ctrl -k 2 -m ctrl
await_session "Ctrl+2" '^workspace 5 Work teal on screen$'
click $workspace_label
keys -M ctrl -k 1 -m ctrl
await_session "Ctrl+1 while the switcher is open" '^workspace 0 Personal violet on screen$'
type_into_page "Ctrl+1 to close the workspace switcher"

# The menu of a tab group. It opens with the name selected: what is typed replaces it, Escape
# leaves it as it was.
right_click $reading_group_header
sleep "$seconds_to_wait_for_a_redraw"
shoot 32-group-menu
keys q -k Escape
type_into_page "Escape to close the group menu"
right_click $reading_group_header
click $button_of_page_one_beside_overlays
type_into_page "a press outside the group menu"

right_click $reading_group_header
keys -k BackSpace -k Return -s 300 "Renamed group" -k Return
await_session "a new name in the group menu" '^group 20 Renamed group teal$'

# A colour leaves the menu open, so the click after it is on the menu still.
right_click $reading_group_header
click $rose_swatch
await_session "a colour of the group menu" '^group 20 Renamed group rose$'
shoot 33-group-recoloured
click $pin_group_item
await_session "Pin group" '^entries 0: g10\[11 12\] 13 g20\[21 22 23\] \| 1 2 '
right_click $pinned_reading_group_header
sleep "$seconds_to_wait_for_a_redraw"
shoot 34-menu-of-pinned-group
click $unpin_group_item
await_session "Unpin group" '^entries 0: g10\[11 12\] 13 \| g20\[21 22 23\] 1 2 '

# The image has no tool that reads the clipboard, so the browser pastes it: into the name of the
# group, where the session file shows it, one link after the other.
right_click $reading_group_header
click $copy_links_item
right_click $reading_group_header
keys -M ctrl -k v -m ctrl -s 300 -k Return
await_session "Copy all links" '^group 20 file://.*/three\.html file://.*/three\.html https://www\.example\.com/documents rose$'
right_click $reading_group_header
keys Reading -k Return
await_session "the name the group had" '^group 20 Reading rose$'

right_click $reading_group_header
click $move_group_item
sleep "$seconds_to_wait_for_a_redraw"
shoot 35-move-group-submenu
click $first_workspace_of_submenu
await_session "a workspace of Move group to workspace" '^entries 5: 8 \| g20\[21 22 23\] 6 7$'
await_session "the workspace on screen to stay" '^workspace 0 Personal violet on screen$'

right_click $later_group_header_without_reading
click $ungroup_item_of_later
await_session "Ungroup" '^entries 0: g10\[11 12\] 13 \| 1 2 31 32 33 34 42 '

# "New tab in group" opens the command bar. Right at the end of the typed text takes the
# completion, a page the session has visited, and Enter opens it in the group.
right_click $tools_group_header
click $new_tab_item_of_tools
sleep "$seconds_to_wait_for_a_redraw"
shoot 36-command-bar-for-group
keys 127 -s 300 -k Right -s 300 -k Return
await_session "New tab in group" '^entries 0: g10\[11 12 [0-9]+\] 13 \| 1 2 '
await_session "the completed address to load in the group's new tab" "^tab [0-9]+ http://$local_pages/two\.html \| Fixture two\$"

right_click $tools_group_header
click $close_group_item_of_tools
await_session "Close group" '^entries 0: 13 \| 1 2 31 '
await_session "the tab below the closed group to come on screen" '^active 13$'

# The command bar. "typed:" is in the title of page one only, so the first row switches to it,
# and the page has the keyboard again once a row is chosen.
run_in_command_bar "typed:"
await_session "Switch to tab in the command bar" '^active 1$'
type_into_page "choosing a row to give the keyboard back to the page"

keys -M ctrl -k t -m ctrl -s 500 fix
sleep "$seconds_to_wait_for_a_redraw"
shoot 37-command-bar
keys -k Escape
type_into_page "Escape to close the command bar"
click $new_tab_row_below_one_pinned_tab
sleep "$seconds_to_wait_for_a_redraw"
shoot 38-command-bar-nothing-typed
click $button_of_page_one_beside_overlays
type_into_page "a press outside the command bar"

# Tab takes the completion shown greyed after the caret.
keys -M ctrl -k t -m ctrl -s 500 127
sleep "$seconds_to_wait_for_a_redraw"
shoot 39-completion
keys -k Tab -s 300 -k Return
await_session "Tab to take the completion" "^tab [0-9]+ http://$local_pages/two\.html \| Fixture two\$"
completed_tab="$(tab_matching "http://$local_pages/two\.html")"
await_session "the completed address to open in a new tab" "^active $completed_tab\$"

# Text with a password among other words goes nowhere: Enter leaves the bar open. What is typed
# over it next lists a search and below it the command of that name, which down and Enter run.
keys -M ctrl -k t -m ctrl -s 500 "a:b@c d" -k Return -s 300 -M ctrl -k a -m ctrl "pin tab" -s 500 -k Down -s 300 -k Return
await_session "a command of the command bar" "^entries 0: 13 $completed_tab \| 1 2 "

run_in_command_bar "$pages/four.html#typed"
await_session "a typed address in the command bar" '^tab [0-9]+ .*/four\.html#typed \| Fixture four$'
typed_tab="$(tab_matching '/four\.html#typed')"
await_session "the typed address to open in a new tab" "^entries 0: 13 $completed_tab \| $typed_tab 1 2 "

# The search opens in a new tab under the search engine's address, which is as far as it gets:
# the engine has no way out of this machine, so the tab shows that the page did not load.
run_in_command_bar "two words"
await_session "a search for two words" '^tab [0-9]+ https://duckduckgo\.com/\?q=two%20words \| $'
await_notice "a search that cannot leave this machine" shown
keys -M ctrl -k w -m ctrl
await_session "closing the tab of the search" "^active $typed_tab\$"

# More rows than the bar is high: up from the first row goes to the last, which the list brings
# into view. The click goes where that row is only while the list is scrolled to its end.
keys -M ctrl -k t -m ctrl -s 500 e -s 300 -k Up
sleep "$seconds_to_wait_for_a_redraw"
shoot 40-command-bar-scrolled
click $last_result_at_list_end
await_session "a click on the last row of the scrolled command bar" '^workspace [0-9]+ Workspace 4 violet on screen$'
quit_browser

# The three overlays in the light theme, for the look of them.
start_browser light
sleep 8
click $workspace_label
sleep "$seconds_to_wait_for_a_redraw"
shoot 41-workspace-switcher-light
keys -k Escape -s 300 -M ctrl -k 2 -m ctrl
await_session "Ctrl+2 in the light theme" '^workspace 5 Work teal on screen$'
right_click $reading_group_header_in_work
pointer move $move_group_item_in_work wait 500
shoot 42-group-menu-light
keys -k Escape -s 300 -M ctrl -k t -m ctrl -s 500 fix
sleep "$seconds_to_wait_for_a_redraw"
shoot 43-command-bar-light
keys -k Escape
quit_browser

if [ -s "$log" ]; then
  cat "$log" >&2
  fail "the browser wrote the lines above to standard error"
fi
echo "all steps passed"
