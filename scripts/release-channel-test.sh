#!/usr/bin/env bash
# Checks scripts/release-channel.sh against the version in crates/shell/Cargo.toml.
set -euo pipefail
script="$(dirname "${BASH_SOURCE[0]}")/release-channel.sh"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$(dirname "${BASH_SOURCE[0]}")/../crates/shell/Cargo.toml")"
minor="${version%.*}"
failures=0

expect() {
  local ref="$1" wanted="$2" output
  if output="$("$script" "$ref" 0123456789abcdef owner/repo 2>/dev/null)"; then
    output="$(grep -E '^(channel|version)=' <<<"$output" | tr '\n' ' ')"
  else
    output=refused
  fi
  if [ "$output" != "$wanted" ]; then
    echo "FAIL $ref: got '$output', wanted '$wanted'"
    failures=$((failures + 1))
  fi
}

expect refs/heads/main "channel=rolling version=$version-dev+0123456 "
expect "refs/tags/v$minor.0" "channel=stable version=$minor.0 "
expect "refs/tags/v$minor.0-alpha.1" "channel=testing version=$minor.0-alpha.1 "
expect "refs/tags/v$minor.0-beta.12" "channel=testing version=$minor.0-beta.12 "
expect "refs/tags/v$minor.1" refused
expect "refs/tags/v$minor.1-beta.1" refused
expect "refs/tags/v$minor.0-beta.0" refused
expect "refs/tags/v$minor.0-rc.1" refused
expect "refs/tags/v$minor.0-beta" refused
expect "refs/tags/v$minor.00" refused
expect "refs/tags/v$minor.0.0" refused
expect "refs/tags/$minor.0" refused
expect refs/tags/v99.0.0 refused
expect refs/heads/milestone-2 refused
expect "refs/tags/v$minor.0-beta.1x" refused

info="$("$script" "refs/tags/v$minor.0" 0123456 owner/repo | sed -n 's/^update_information=//p')"
[ "$info" = "gh-releases-zsync|owner|repo|latest|Browser-*-x86_64.AppImage.zsync" ] ||
  { echo "FAIL stable update information: $info"; failures=$((failures + 1)); }

for channel in testing rolling; do
  ref=refs/heads/main
  [ "$channel" = testing ] && ref="refs/tags/v$minor.0-beta.1"
  info="$("$script" "$ref" 0123456 owner/repo | sed -n 's/^update_information=//p')"
  [ "$info" = "gh-releases-zsync|owner|repo|$channel|Browser-*-x86_64.AppImage.zsync" ] ||
    { echo "FAIL $channel update information: $info"; failures=$((failures + 1)); }
done

# With the crate at a patch version, only the last-number rule can refuse the tag.
patched="$(mktemp -d)"
trap 'rm -rf "$patched"' EXIT
mkdir -p "$patched/scripts" "$patched/crates/shell"
cp "$script" "$patched/scripts/"
printf 'version = "%s.1"\n' "$minor" >"$patched/crates/shell/Cargo.toml"
if "$patched/scripts/release-channel.sh" "refs/tags/v$minor.1" 0123456 owner/repo >/dev/null 2>&1; then
  echo "FAIL v$minor.1 was accepted with the crate at $minor.1"
  failures=$((failures + 1))
fi

[ "$failures" = 0 ] && echo "release-channel: all cases pass"
exit "$failures"
