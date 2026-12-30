#!/usr/bin/env bash
# Builds "Vinyl Scrobbler.app", sandboxed as it is in the App Store.
#
#   ./scripts/bundle.sh [debug|release]
#
# Environment:
#   ARCHS          "arm64", "x86_64" or both. Defaults to this Mac's.
#   STORE          Set to anything to give the app its real bundle ID, as archive.sh and
#                  xcode.sh do. Otherwise it ends in ".dev", so that a build being tried out
#                  has settings of its own and leaves the installed app's alone. A release
#                  with it also has to have the credentials.
#   BUNDLE_DIR     Where to put the app. Defaults to target/bundle.
#   FEATURES       Cargo features, such as "driver metal-capture". Development only.
#   SIGN_IDENTITY  A code-signing identity. Defaults to an ad-hoc signature, which runs on
#                  this Mac, but where Apple Music and Shazam will not answer: they want
#                  the app's real App ID.
#
# Prints the path of the app on its last line.
set -euo pipefail
cd "$(dirname "$0")/.."

profile="${1:-release}"
archs="${ARCHS:-$(uname -m)}"
identity="${SIGN_IDENTITY:--}"
packaging=packaging/macos

# Xcode's own SDK when it is there, so that the app says it was built with a real one.
xcode=/Applications/Xcode.app/Contents/Developer
if [[ -z "${DEVELOPER_DIR:-}" && -d "$xcode" ]]; then
    export DEVELOPER_DIR="$xcode"
fi

if [[ "$profile" == release && -n "${STORE:-}" ]]; then
    for name in DISCOGS_CONSUMER_KEY DISCOGS_CONSUMER_SECRET LASTFM_API_KEY LASTFM_API_SECRET; do
        if [[ -z "${!name:-}" ]] && ! grep -qE "^$name=.+" secrets.env 2>/dev/null; then
            echo "error: $name is not set. Copy secrets.env.example to secrets.env and fill it in." >&2
            exit 1
        fi
    done
fi

if [[ "$profile" == release ]]; then
    # Rust writes the path of each source file into its panic messages, and this Mac's
    # user name with it.
    export RUSTFLAGS="--remap-path-prefix=$PWD=. --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=crates --remap-path-prefix=$HOME=~"
fi

app="${BUNDLE_DIR:-target/bundle}/$profile/Vinyl Scrobbler.app"
executable="$app/Contents/MacOS/Vinyl Scrobbler"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

slices=()
for arch in $archs; do
    case "$arch" in
        arm64) target=aarch64-apple-darwin ;;
        x86_64) target=x86_64-apple-darwin ;;
        *) echo "There is no Mac with a \"$arch\" processor." >&2; exit 1 ;;
    esac
    if ! rustup target list --installed | grep -qx "$target"; then
        echo "Rust cannot build for $arch yet. Run: rustup target add $target" >&2
        exit 1
    fi
    build=(cargo build --locked --bin vinyl-scrobbler --target "$target")
    [[ "$profile" == release ]] && build+=(--release)
    [[ -n "${FEATURES:-}" ]] && build+=(--features "$FEATURES")
    "${build[@]}" >&2
    slices+=("target/$target/$profile/vinyl-scrobbler")
done
lipo -create "${slices[@]}" -output "$executable"

cp "$packaging/AppIcon.icns" "$packaging/Assets.car" "$app/Contents/Resources/"
plist="$app/Contents/Info.plist"
cp "$packaging/Info.plist" "$plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

# "2.0.0" in Cargo.toml is "2.0" in the App Store.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
version="${version%.0}"
set_plist() { plutil -replace "$1" -string "$2" "$plist"; }
[[ -n "${STORE:-}" ]] || set_plist CFBundleIdentifier "$(plutil -extract CFBundleIdentifier raw "$plist").dev"
set_plist CFBundleShortVersionString "$version"
set_plist CFBundleVersion "$(<"$packaging/build-number")"
# What Xcode writes in every app it builds, and App Store Connect looks for.
set_plist BuildMachineOSBuild "$(sw_vers -buildVersion)"
set_plist DTCompiler com.apple.compilers.llvm.clang.1_0
set_plist DTPlatformName macosx
set_plist DTPlatformVersion "$(xcrun --sdk macosx --show-sdk-version)"
set_plist DTSDKName "macosx$(xcrun --sdk macosx --show-sdk-version)"
set_plist DTSDKBuild "$(xcrun --sdk macosx --show-sdk-build-version)"
set_plist DTPlatformBuild "$(xcrun --sdk macosx --show-sdk-build-version)"
if [[ -n "${DEVELOPER_DIR:-}" && -f "$DEVELOPER_DIR/../Info.plist" ]]; then
    set_plist DTXcode "$(plutil -extract DTXcode raw "$DEVELOPER_DIR/../Info.plist")"
    set_plist DTXcodeBuild "$(plutil -extract ProductBuildVersion raw "$DEVELOPER_DIR/../version.plist")"
fi

if [[ "$profile" == release ]]; then
    # The symbols go in a file of their own beside the app, for reading crash reports.
    rm -rf "$app.dSYM"
    dsymutil "$executable" -o "$app.dSYM" >&2
    strip -rSTx "$executable"
fi

sign=(codesign --force --sign "$identity" --entitlements "$packaging/VinylScrobbler.entitlements" --options runtime)
[[ "$identity" == - ]] && sign+=(--timestamp=none)
"${sign[@]}" "$app" >&2
codesign --verify --strict "$app"

echo "$app"
