#!/usr/bin/env bash
# Runs a command on a headless Wayland desktop (sway, software rendering) inside the dev container,
# so a window can be opened, looked at and driven without a screen. Stops the desktop afterwards
# and exits with the command's status.
# Usage: scripts/dev.sh scripts/headless.sh <command...>
#
#   BROWSER_OUTPUT  size of the output in device pixels, 1440x900 unless set
#   BROWSER_SCALE   scale of the output, 1 unless set
#
# The command gets WAYLAND_DISPLAY, SWAYSOCK and BROWSER_OUTPUT, which is all these need:
#   grim FILE.png                               picture of the output
#   wtype TEXT, wtype -k Return                 keys to the focused window
#   vpointer "$BROWSER_OUTPUT" move X Y click   pointer, X Y in picture pixels (dev/vpointer.c)
#   swaymsg output HEADLESS-1 scale 2           anything else sway can do
#
# Worked example: open the browser, type an address, click, with a picture before and after.
# The waits are needed: a window takes seconds to appear under software rendering, and sway
# drops what a virtual keyboard or pointer sends in its first moments.
#   scripts/dev.sh scripts/headless.sh sh -c '
#     target/debug/browser &
#     sleep 6
#     grim target/1-start.png
#     wtype -s 1000 example.org -k Return
#     vpointer "$BROWSER_OUTPUT" wait 800 move 700 400 wait 300 click wait 300
#     grim target/2-clicked.png
#     kill $!'
set -euo pipefail
: "${1:?usage: scripts/headless.sh <command...>}"

if [ ! -e /run/.containerenv ]; then
  echo "scripts/headless.sh: runs only inside the dev container: scripts/dev.sh scripts/headless.sh <command...>" >&2
  exit 1
fi

export BROWSER_OUTPUT="${BROWSER_OUTPUT:-1440x900}"
output_scale="${BROWSER_SCALE:-1}"
seconds_to_wait_for_sway=10

XDG_RUNTIME_DIR="$(mktemp -d)"
export XDG_RUNTIME_DIR
# sway creates its control socket at this path when the variable is set before it starts.
export SWAYSOCK="$XDG_RUNTIME_DIR/sway.sock"
# The container has no GPU: Mesa draws GL in software, and lavapipe is the only Vulkan driver installed.
export LIBGL_ALWAYS_SOFTWARE=1
# WebKit sandboxes its helper processes with bubblewrap, which cannot nest inside rootless podman,
# so no page would load here with the sandbox on. This script is the only place that may set the
# variable: the application never sets it and never depends on it.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1

stop_sway() {
  # No sway runs yet when its configuration was refused.
  if [ -n "${sway_pid:-}" ]; then
    kill "$sway_pid" 2>/dev/null || true
    wait "$sway_pid" || true
  fi
  rm -r "$XDG_RUNTIME_DIR"
}
trap stop_sway EXIT

# Xwayland and swaybg are not in the image; without the two lines sway reports both as errors.
cat >"$XDG_RUNTIME_DIR/sway.conf" <<EOF
output HEADLESS-1 resolution $BROWSER_OUTPUT scale $output_scale
default_border none
xwayland disable
swaybg_command -
EOF
sway=(env WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway --config "$XDG_RUNTIME_DIR/sway.conf")
# sway starts even when it cannot read a line of its configuration, on an output of another
# size, so a bad BROWSER_OUTPUT or BROWSER_SCALE has to stop the script here.
"${sway[@]}" --validate
"${sway[@]}" &
sway_pid=$!

# sway answers on its control socket once its output exists.
until swaymsg --quiet --type get_outputs 2>/dev/null; do
  if ! kill -0 "$sway_pid" 2>/dev/null || ((SECONDS > seconds_to_wait_for_sway)); then
    echo "scripts/headless.sh: sway did not start" >&2
    exit 1
  fi
  sleep 0.1
done
# sway takes the first free name from wayland-1 upwards, and the runtime folder is new.
export WAYLAND_DISPLAY=wayland-1

"$@"
