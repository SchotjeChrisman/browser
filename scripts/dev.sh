#!/usr/bin/env bash
# Runs a command in the flake's dev shell inside a container, because the host has neither Nix nor Rust.
# Examples: scripts/dev.sh cargo test -p browser-core
#           printf '%s\n' example.org | scripts/dev.sh target/debug/examples/address_probe
set -euo pipefail

repository="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Outside the repository, so crate sources stay readable from the host without showing up in git.
cargo_home="${BROWSER_CARGO_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/browser/cargo}"
mkdir -p "$cargo_home"

# --interactive hands standard input to the command; no terminal is asked for, so it also runs
# from scripts and agents.
exec podman run --rm --interactive \
  --volume browser-nix:/nix \
  --volume "$repository":/work --workdir /work \
  --volume "$cargo_home":/cargo --env CARGO_HOME=/cargo \
  docker.io/nixos/nix:latest sh -c '
    git config --global --add safe.directory /work
    exec nix --extra-experimental-features "nix-command flakes" develop --command "$@"
  ' dev-shell "$@"
