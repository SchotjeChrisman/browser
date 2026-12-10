#!/usr/bin/env bash
# Rebuilds and reruns every spike check in the throwaway browser-spike container.
# Logs and screenshots land in spike/out/. Run from the host: spike/run.sh
set -euo pipefail
spike_dir=$(cd "$(dirname "$0")" && pwd)

if [ -z "${INSIDE_SPIKE_CONTAINER:-}" ]; then
    podman build -t browser-spike -f "$spike_dir/Containerfile" "$spike_dir"
    exec podman run --rm -e INSIDE_SPIKE_CONTAINER=1 \
        -v browser-spike-cargo:/cargo -v browser-spike-target:/target -v "$spike_dir":/spike \
        browser-spike /spike/run.sh
fi

out=/spike/out
bin=/target/release
output_width=1440
output_height=900
page=file:///spike/test.html
https_page=https://example.org/
virtual_pointer_protocol=/usr/share/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml

mkdir -p "$out"
rm -f "$out"/*
cd /spike

failures=0
# require <label> <command...>: one line per check, and the script exits non-zero if any failed.
require() {
    local label=$1
    shift
    if "$@" >/dev/null 2>&1; then echo "PASS $label"; else echo "FAIL $label"; failures=$((failures + 1)); fi
}

echo "== symbol check"
{
    pacman -Q wpewebkit rust mesa sway
    for library in $(pacman -Qlq wpewebkit | grep '\.so'); do
        [ -L "$library" ] && continue
        nm -D --defined-only "$library" | grep wpe_display_headless_new | sed "s|^|$library: |" || true
    done
    grep -n 'define WPE_SETTING_DARK_MODE' /usr/include/wpe-webkit-2.0/wpe-platform/wpe/WPESettings.h
} | tee "$out/symbols.log"

echo "== build"
cargo build --release 2>&1 | tee "$out/build.log" | grep -v '^ *\(Compiling\|Downloaded\|Downloading\)' || true
[ -x $bin/spike ] && [ -x $bin/wpe_probe ] && [ -x $bin/gpui_only ]
wayland-scanner client-header $virtual_pointer_protocol /tmp/wlr-virtual-pointer-unstable-v1-client-protocol.h
wayland-scanner private-code $virtual_pointer_protocol /tmp/wlr-virtual-pointer-unstable-v1-protocol.c
cc -O1 -I/tmp -o /tmp/vpointer vpointer.c /tmp/wlr-virtual-pointer-unstable-v1-protocol.c -lwayland-client

export XDG_RUNTIME_DIR=/tmp/run HOME=/tmp/home
mkdir -p -m700 $XDG_RUNTIME_DIR $HOME
export LIBGL_ALWAYS_SOFTWARE=1
# Allowed only in this container: bubblewrap cannot nest in rootless podman.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1

echo "== step 3: WPE alone (no compositor)"
$bin/wpe_probe "$page" "$https_page" 2>"$out/wpe_probe.stderr.log" | tee "$out/wpe_probe.log" || true
require "probe reports no failure" grep -q '^probe: 0 failure' "$out/wpe_probe.log"

echo "== sway headless"
printf 'output HEADLESS-1 resolution %sx%s\ndefault_border none\n' $output_width $output_height > /tmp/sway.conf
# Arch gives sway the cap_sys_nice file capability, which rootless podman refuses to exec; a copy has none.
cp /usr/bin/sway /tmp/sway
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 /tmp/sway -c /tmp/sway.conf >"$out/sway.log" 2>&1 &
compositor=$!
sleep 3
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(echo $XDG_RUNTIME_DIR/sway-ipc.*.sock)
pointer() { /tmp/vpointer $output_width $output_height "$@"; }
shot() { grim "$out/$1.png" && echo "shot $1"; }

echo "== step 2: GPUI alone"
$bin/gpui_only >"$out/gpui_only.log" 2>&1 &
app=$!
sleep 6
shot gpui_only_1
sleep 1.2
shot gpui_only_2
echo "gpui_only software renderers mapped: $(grep -o 'libvulkan_lvp[^ ]*\|libgallium[^ ]*' /proc/$app/maps | sort -u | tr '\n' ' ')"
swaymsg -q seat seat0 cursor set 700 400
swaymsg -q seat seat0 cursor press button1
swaymsg -q seat seat0 cursor release button1
sleep 0.5
echo "gpui_only mouse downs after swaymsg cursor press: $(grep -c 'mouse down' "$out/gpui_only.log" || true)"
pointer wait 800 move 700 400 wait 300 click wait 300 scroll 1 wait 500
kill $app; wait $app 2>/dev/null || true
echo "gpui_only frames logged: $(grep -c 'frame' "$out/gpui_only.log" || true)"
grep 'mouse down\|scroll' "$out/gpui_only.log" || true
require "gpui_only: the two screenshots differ" sh -c "! cmp -s $out/gpui_only_1.png $out/gpui_only_2.png"
require "gpui_only: virtual pointer click arrives" grep -q 'mouse down' "$out/gpui_only.log"

echo "== GPUI paint cost: redraw every frame, same image against a new image"
for mode in redraw upload; do
    $bin/gpui_only $mode >"$out/gpui_only_$mode.log" 2>&1 &
    app=$!
    sleep 9
    kill $app; wait $app 2>/dev/null || true
    echo "$mode: $(grep -o '[0-9.]* redraws per second' "$out/gpui_only_$mode.log" | tr '\n' ' ')"
done

echo "== step 4: joined"
$bin/spike "$page" >"$out/joined.log" 2>&1 &
app=$!
sleep 8
shot joined_1_start
wtype -s 1000 hello
sleep 1
shot joined_2_typed
# Page coordinates of the button centre are (280, 60); the page starts right of the 264 px sidebar.
pointer wait 800 move 544 60 wait 300 click wait 800
shot joined_3_clicked
pointer wait 800 move 800 500 wait 300 scroll 3 wait 1200
shot joined_4_scrolled
sleep 1.5
shot joined_5_counter
kill $app; wait $app 2>/dev/null || true
grep 'title\|stats\|scroll\|mouse down' "$out/joined.log" || true
require "joined: wtype text reaches the page" grep -q 'title "typed:hello"' "$out/joined.log"
require "joined: pointer click reaches the page" grep -q 'title "clicked"' "$out/joined.log"
require "joined: wheel down (negative delta) scrolls the page down" grep -q 'title "scrolled:[1-9]' "$out/joined.log"
require "joined: counter shots differ" sh -c "! cmp -s $out/joined_4_scrolled.png $out/joined_5_counter.png"

echo "== step 4: https page in the window"
$bin/spike "$https_page" >"$out/joined_https.log" 2>&1 &
app=$!
sleep 10
shot joined_6_https
kill $app; wait $app 2>/dev/null || true
grep 'title\|load failed' "$out/joined_https.log" || true
require "joined: https page loads" grep -q 'title "Example Domain"' "$out/joined_https.log"

echo "== step 4: joined at output scale 2 (2880x1800 device pixels)"
swaymsg -q output HEADLESS-1 resolution 2880x1800 scale 2
$bin/spike "$page" >"$out/joined_scale2.log" 2>&1 &
app=$!
sleep 10
shot joined_7_scale2
kill $app; wait $app 2>/dev/null || true
grep 'page area\|window scale\|stats' "$out/joined_scale2.log" || true
require "joined: scale 2 reaches the engine" grep -q 'window scale 2' "$out/joined_scale2.log"

kill $compositor
echo "== done with $failures failed check(s); logs and screenshots are in spike/out. Look at the screenshots: the checks above read logs only."
exit $((failures > 0))
