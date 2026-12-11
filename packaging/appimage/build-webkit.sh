#!/usr/bin/env bash
# Builds WPE WebKit for the AppImage and installs it under the prefix given.
# Developer mode is on because only there does WebKit take its helper processes from
# WEBKIT_EXEC_PATH, and an AppImage is mounted somewhere else on every start. The developer-only
# parts that mode would also switch on are switched off again below.
# Usage: packaging/appimage/build-webkit.sh /opt/wpewebkit
set -euo pipefail
prefix="${1:?usage: build-webkit.sh <prefix>}"

version=2.54.4
# As published in https://wpewebkit.org/releases/wpewebkit-2.54.4.tar.xz.sums
checksum=1c26f099933666c14a87424907a67b0cb08263e8ea7c7065af644817c05051f7
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl --fail --location --silent --show-error --output "$work/webkit.tar.xz" \
  "https://wpewebkit.org/releases/wpewebkit-$version.tar.xz"
echo "$checksum  $work/webkit.tar.xz" | sha256sum --check --quiet
tar --extract --file "$work/webkit.tar.xz" --directory "$work"

cmake -S "$work/wpewebkit-$version" -B "$work/build" -G Ninja \
  -DPORT=WPE \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$prefix" \
  -DDEVELOPER_MODE=ON \
  -DDEVELOPER_MODE_FATAL_WARNINGS=OFF \
  -DENABLE_API_TESTS=OFF \
  -DENABLE_LAYOUT_TESTS=OFF \
  -DENABLE_MINIBROWSER=OFF \
  -DENABLE_THUNDER=OFF \
  -DENABLE_WPE_QT_API=OFF \
  -DENABLE_JSC_RESTRICTED_OPTIONS_BY_DEFAULT=OFF \
  -DCLANGD_AUTO_SETUP=OFF \
  -DENABLE_BUBBLEWRAP_SANDBOX=ON \
  -DBWRAP_EXECUTABLE=/usr/bin/bwrap \
  -DDBUS_PROXY_EXECUTABLE=/usr/bin/xdg-dbus-proxy \
  -DENABLE_WPE_PLATFORM=ON \
  -DENABLE_WPE_PLATFORM_HEADLESS=ON \
  -DENABLE_WPE_PLATFORM_WAYLAND=OFF \
  -DENABLE_WPE_PLATFORM_DRM=OFF \
  -DENABLE_WPE_LEGACY_API=OFF \
  -DENABLE_INTROSPECTION=OFF \
  -DENABLE_DOCUMENTATION=OFF \
  -DENABLE_WEBDRIVER=OFF \
  -DENABLE_SPEECH_SYNTHESIS=OFF \
  -DENABLE_GAMEPAD=OFF \
  -DUSE_LIBBACKTRACE=OFF \
  -DUSE_SYSPROF_CAPTURE=OFF
cmake --build "$work/build"
cmake --install "$work/build"
