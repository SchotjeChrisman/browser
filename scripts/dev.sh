#!/usr/bin/env bash
# Runs a command in the dev container, because the host has neither Rust nor WPE WebKit.
# The repository is mounted at /work and is the working directory, whatever the caller's is.
# Examples: scripts/dev.sh cargo test -p browser-core
#           printf '%s\n' example.org | scripts/dev.sh target/debug/examples/address_probe
#           scripts/dev.sh scripts/headless.sh target/debug/browser
set -euo pipefail
: "${1:?usage: scripts/dev.sh <command...>}"

repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
image=browser-dev
image_source="$repository/dev"
# Outside the repository, so crate sources stay readable from the host without showing up in git.
cargo_home="${BROWSER_CARGO_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/browser/cargo}"
mkdir -p "$cargo_home"

image_is_current() {
  podman image exists "$image" || return 1
  local built_at
  built_at="$(podman image inspect --format '{{.Created.Unix}}' "$image")"
  [ -z "$(find "$image_source" -type f -newermt "@$built_at" -print -quit)" ]
}

build_image() {
  local replaced_image
  replaced_image="$(podman image inspect --format '{{.Id}}' "$image" 2>/dev/null || true)"
  # The label differs on every build. Without it a build answered whole from the layer cache
  # returns the old image with its old creation time, and the image would look stale for ever.
  podman build --tag "$image" --label "built-at=$(date +%s)" \
    --file "$image_source/Containerfile" "$image_source" </dev/null
  if [ -n "$replaced_image" ]; then
    podman rmi "$replaced_image" || echo "scripts/dev.sh: left the replaced image $replaced_image in place" >&2
  fi
}

# The lock keeps commands started together from each building the image. Build output goes to
# standard error so that standard output carries the command's output only.
(
  flock 9
  image_is_current || build_image
) 9<"$image_source/Containerfile" >&2

# --interactive hands standard input to the command; no terminal is asked for, so it also runs
# from scripts and agents. --init puts a small init at process 1, so the command dies on Ctrl-C
# like any other process and the helper processes WebKit leaves behind are reaped. The caller's
# BROWSER_ variables reach the command, so BROWSER_SCALE=2 scripts/dev.sh scripts/headless.sh works.
exec podman run --rm --interactive --init \
  --volume "$repository":/work --workdir /work \
  --volume "$cargo_home":/cargo --env CARGO_HOME=/cargo \
  --env 'BROWSER_*' \
  "$image" "$@"
