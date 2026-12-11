#!/usr/bin/env bash
# Gathers the browser, WPE WebKit, GStreamer and every library they load into an AppDir, each
# file pointed at its neighbours with RUNPATH. What every desktop has and must match its own
# drivers and settings stays out: the C and C++ runtimes, graphics and Wayland, GLib (whose
# module folder brings the system's TLS backend and certificate store), fonts and D-Bus.
# Usage: packaging/appimage/make-appdir.sh <webkit prefix> <browser binary> <AppDir>
set -euo pipefail
webkit="${1:?usage: make-appdir.sh <webkit prefix> <browser binary> <AppDir>}"
browser="${2:?usage: make-appdir.sh <webkit prefix> <browser binary> <AppDir>}"
appdir="${3:?usage: make-appdir.sh <webkit prefix> <browser binary> <AppDir>}"

packaging="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app_id=io.github.SchotjeChrisman.Browser
system_libraries=/usr/lib/x86_64-linux-gnu
from_the_system='^(ld-linux.*|linux-vdso|libc|libm|libdl|libpthread|librt|libresolv|libutil|libgcc_s|libstdc\+\+|libGL[A-Za-z]*|libEGL|libOpenGL|libGLES[A-Za-z0-9_]*|libgbm|libdrm(_[a-z0-9]+)?|libva(-[a-z]+)?|libvulkan|libwayland-[a-z]+|libxkbcommon(-x11)?|libX[A-Za-z0-9]*|libxcb(-[a-z0-9]+)*|libglib-2\.0|libgobject-2\.0|libgio-2\.0|libgmodule-2\.0|libgthread-2\.0|libfontconfig|libfreetype|libdbus-1|libsystemd|libudev|libz|libexpat|libasound|libpulse)\.so'
# These GStreamer plugins draw into toolkit windows the browser never opens.
toolkit_plugins='libgst(gtk|gtkwayland|qml6|qmlgl|ximagesink|xvimagesink)\.so'

rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/lib" "$appdir/usr/libexec/gstreamer-1.0"

install -m755 "$browser" "$appdir/usr/bin/browser"
cp -a "$webkit"/lib/libWPE*.so* "$appdir/usr/lib/"
cp -a "$webkit/lib/wpe-webkit-2.0" "$appdir/usr/lib/"
cp -a "$webkit/libexec/wpe-webkit-2.0" "$appdir/usr/libexec/"
cp -a "$system_libraries/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner" "$appdir/usr/libexec/gstreamer-1.0/"
mkdir "$appdir/usr/lib/gstreamer-1.0"
for plugin in "$system_libraries"/gstreamer-1.0/*.so; do
  [[ "$(basename "$plugin")" =~ $toolkit_plugins ]] || cp "$plugin" "$appdir/usr/lib/gstreamer-1.0/"
done

elf_files() {
  find "$appdir/usr" -type f \( -name '*.so*' -o -perm -u+x \) -exec sh -c 'head -c4 "$1" | grep -q ELF' _ {} \; -print
}

# ldd lists the whole tree of each file, so one pass over the files gathered so far is enough.
elf_files | while read -r file; do
  LD_LIBRARY_PATH="$webkit/lib" ldd "$file" | awk '$2 == "=>" && $3 ~ /^\// { print $3 }'
done | sort -u | while read -r library; do
  name="$(basename "$library")"
  [[ "$name" =~ $from_the_system ]] && continue
  [ -e "$appdir/usr/lib/$name" ] || cp -L "$library" "$appdir/usr/lib/$name"
done

unresolved="$(elf_files | xargs -n1 env LD_LIBRARY_PATH="$appdir/usr/lib" ldd | grep 'not found' || true)"
[ -z "$unresolved" ] || { echo "make-appdir.sh: libraries not found:" >&2; echo "$unresolved" >&2; exit 1; }

patchelf --set-rpath '$ORIGIN/../lib' "$appdir/usr/bin/browser"
patchelf --set-rpath '$ORIGIN/../../lib' "$appdir"/usr/libexec/*/*
patchelf --set-rpath '$ORIGIN/..' "$appdir"/usr/lib/gstreamer-1.0/*.so
patchelf --set-rpath '$ORIGIN/../..' "$appdir"/usr/lib/wpe-webkit-2.0/injected-bundle/*.so
find "$appdir/usr/lib" -maxdepth 1 -type f -name '*.so*' -exec patchelf --set-rpath '$ORIGIN' {} \;
strip "$appdir/usr/bin/browser"

install -m755 "$packaging/appimage/AppRun" "$appdir/AppRun"
install -m644 "$packaging/$app_id.desktop" "$appdir/$app_id.desktop"
install -m644 "$packaging/$app_id.svg" "$appdir/$app_id.svg"
install -Dm644 "$packaging/$app_id.desktop" -t "$appdir/usr/share/applications"
install -Dm644 "$packaging/$app_id.svg" -t "$appdir/usr/share/icons/hicolor/scalable/apps"
install -Dm644 "$packaging/$app_id.metainfo.xml" -t "$appdir/usr/share/metainfo"
