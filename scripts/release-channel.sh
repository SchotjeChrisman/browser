#!/usr/bin/env bash
# Decides which release a push makes and prints it as key=value lines for $GITHUB_OUTPUT.
#   stable    tag vX.Y.0             The last number is always 0: a fix is a new minor version.
#   testing   tag vX.Y.0-alpha.N     Alphas and betas get fixes as the next N.
#             tag vX.Y.0-beta.N
#   rolling   branch main            Every push, versioned X.Y.Z-dev+<commit>.
# A tag's X.Y.0 must be the version in crates/shell/Cargo.toml. Anything else is refused.
# Usage: scripts/release-channel.sh <git ref> <commit> <owner/repository>
set -euo pipefail
ref="${1:?usage: release-channel.sh <git ref> <commit> <owner/repository>}"
commit="${2:?usage: release-channel.sh <git ref> <commit> <owner/repository>}"
repository="${3:?usage: release-channel.sh <git ref> <commit> <owner/repository>}"

repository_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
crate_version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repository_root/crates/shell/Cargo.toml")"
number='(0|[1-9][0-9]*)'

refuse() {
  echo "release-channel.sh: $*" >&2
  exit 1
}

if [ "$ref" = refs/heads/main ]; then
  channel=rolling
  version="$crate_version-dev+${commit:0:7}"
  release_tag=rolling
elif [[ "$ref" =~ ^refs/tags/v($number\.$number\.$number)(-(alpha|beta)\.[1-9][0-9]*)?$ ]]; then
  tag="${ref#refs/tags/}"
  version="${tag#v}"
  base="${BASH_REMATCH[1]}"
  [ "${BASH_REMATCH[4]}" = 0 ] ||
    refuse "$tag: a release's last number is always 0; a fix needs a new minor version"
  [ "$base" = "$crate_version" ] ||
    refuse "$tag: crates/shell/Cargo.toml says $crate_version"
  if [ -n "${BASH_REMATCH[5]}" ]; then
    channel=testing
    release_tag=testing
  else
    channel=stable
    release_tag=latest
  fi
else
  refuse "$ref is not main and not a release tag (vX.Y.0, vX.Y.0-alpha.N, vX.Y.0-beta.N)"
fi

echo "channel=$channel"
echo "version=$version"
# AppImageUpdate follows the release named here: the newest stable release, or the testing and rolling
# releases, which are replaced on every alpha or beta and every push to main.
echo "update_information=gh-releases-zsync|${repository%/*}|${repository#*/}|$release_tag|Browser-*-x86_64.AppImage.zsync"
