#!/bin/sh
# Puts a copy of one of the patched crates in vendor/, as published on crates.io, with
# this app's patches applied. vendor/README.md says why the crates are patched and how to
# move to a new version.
#
# The published crate is taken from Cargo's download cache on this Mac, which Cargo checked
# when it downloaded it, or else from crates.io, checked against the checksum in the
# crates.io index. Its patches, patches/<crate>/*.patch, are applied in the order of their
# names, and each file they change is given a first line saying so, as the Apache licence
# asks of a changed file. Nothing else in the copy is changed. If a patch does not apply,
# it stops and vendor/ is left as it was.
#
# It writes only under vendor/, and in a temporary folder that it removes. It uses tar and
# git, and for a download curl, shasum and python3.
#
# Usage: scripts/vendor.sh <crate> <version>
#   for example: scripts/vendor.sh gpui_platform_macos 0.3.0

set -eu

cd "$(dirname "$0")/.."

case "${1:-}" in
    --help|-h|"")
        sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'
        [ -n "${1:-}" ] && exit 0
        exit 1
        ;;
esac
[ $# -eq 2 ] || { echo "vendor: give a crate and a version, as in: scripts/vendor.sh gpui_platform_macos 0.3.0" >&2; exit 1; }

crate="$1"
version="$2"

case "$crate" in
    *[!A-Za-z0-9_-]*) echo "vendor: $crate is not a crate name" >&2; exit 1 ;;
esac
case "$version" in
    *[!0-9A-Za-z.+-]*|"") echo "vendor: $version is not a version" >&2; exit 1 ;;
esac
if [ ! -d "patches/$crate" ]; then
    echo "vendor: there are no patches for $crate: patches/$crate does not exist" >&2
    exit 1
fi
set -- "patches/$crate"/*.patch
if [ ! -f "$1" ]; then
    echo "vendor: patches/$crate holds no .patch files" >&2
    exit 1
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/vinyl-vendor.XXXXXX")"
trap 'rm -rf "$work"' EXIT

# The published crate, as Cargo downloaded it.
archive=""
for cached in "${CARGO_HOME:-$HOME/.cargo}"/registry/cache/*/"$crate-$version.crate"; do
    if [ -f "$cached" ]; then
        archive="$cached"
        break
    fi
done
if [ -z "$archive" ]; then
    # From crates.io, checked against the index. The index keeps a crate's versions in a
    # file whose folder depends on the length of its name.
    lower="$(printf '%s' "$crate" | tr 'A-Z' 'a-z')"
    case "${#lower}" in
        1) index="1/$lower" ;;
        2) index="2/$lower" ;;
        3) index="3/$(printf '%s' "$lower" | cut -c1)/$lower" ;;
        *) index="$(printf '%s' "$lower" | cut -c1-2)/$(printf '%s' "$lower" | cut -c3-4)/$lower" ;;
    esac
    echo "vendor: $crate $version is not in Cargo's cache; downloading it from crates.io"
    curl -fsSL "https://index.crates.io/$index" -o "$work/index" ||
        { echo "vendor: could not read the crates.io index for $crate" >&2; exit 1; }
    expected="$(python3 -I -c '
import json, sys
for line in open(sys.argv[1], encoding="utf-8"):
    entry = json.loads(line)
    if entry.get("vers") == sys.argv[2]:
        print(entry["cksum"])
' "$work/index" "$version")"
    [ -n "$expected" ] || { echo "vendor: crates.io has no $crate $version" >&2; exit 1; }
    curl -fsSL "https://static.crates.io/crates/$crate/$crate-$version.crate" -o "$work/crate.crate" ||
        { echo "vendor: could not download $crate $version from crates.io" >&2; exit 1; }
    actual="$(shasum -a 256 "$work/crate.crate" | cut -d' ' -f1)"
    if [ "$actual" != "$expected" ]; then
        echo "vendor: the download of $crate $version does not match the checksum in the crates.io index" >&2
        exit 1
    fi
    archive="$work/crate.crate"
fi


mkdir "$work/unpacked"
tar -xzf "$archive" -C "$work/unpacked"
published="$work/unpacked/$crate-$version"
if [ ! -f "$published/Cargo.toml" ]; then
    echo "vendor: $archive does not hold $crate-$version/Cargo.toml" >&2
    exit 1
fi

# The patches are applied with git, in a repository of the temporary folder's own, so
# that where this checkout is makes no difference to them.
git -C "$work" init -q
mv "$published" "$work/$crate"
for patch in "$@"; do
    if ! printed="$(git -C "$work" apply --directory="$crate" --whitespace=nowarn "$PWD/$patch" 2>&1)"; then
        echo "vendor: $patch does not apply to $crate $version:" >&2
        printf '%s\n' "$printed" | sed 's/^/vendor:   /' >&2
        echo "vendor: vendor/$crate is unchanged. Bring the patch up to date with $crate $version (vendor/README.md)." >&2
        exit 1
    fi
done

# Each changed file says so on its first line.
changed="$(for patch in "$@"; do git -C "$work" apply --numstat "$PWD/$patch"; done | cut -f3 | sort -u)"
for file in $changed; do
    case "$file" in
        *.rs) mark="//" ;;
        *.toml) mark="#" ;;
        *) echo "vendor: $file is changed by a patch, and this script cannot mark a file of its kind as changed" >&2; exit 1 ;;
    esac
    path="$work/$crate/$file"
    { printf '%s Changed for Vinyl Scrobbler: see patches/%s/ and vendor/README.md in its source.\n' "$mark" "$crate"; cat "$path"; } > "$path.marked"
    mv "$path.marked" "$path"
done
rm -rf "$work/.git"

mkdir -p vendor
rm -rf "vendor/$crate"
mv "$work/$crate" "vendor/$crate"

count=$#
echo "vendor: vendor/$crate is $crate $version from crates.io, with $count patches from patches/$crate"
echo "vendor: run cargo build to bring Cargo.lock up to date"
