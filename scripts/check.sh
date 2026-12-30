#!/usr/bin/env bash
# Everything that should pass before a commit.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# The vendored crate is what crates.io has with the patches applied, and nothing else.
version="$(sed -n '/^name = "gpui_platform_macos"/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)"
before="$(find vendor/gpui_platform_macos -type f -print0 | sort -z | xargs -0 shasum | shasum)"
sh scripts/vendor.sh gpui_platform_macos "$version" >/dev/null
after="$(find vendor/gpui_platform_macos -type f -print0 | sort -z | xargs -0 shasum | shasum)"
[[ "$before" == "$after" ]] || { echo "vendor/ had changes that are not in patches/" >&2; exit 1; }
echo "All good."
