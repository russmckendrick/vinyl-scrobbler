#!/usr/bin/env bash
# What "Vinyl Scrobbler.xcodeproj" runs in place of compiling: has bundle.sh make the app,
# and puts the program and the version into the one that Xcode is making. Xcode adds the
# icon and signs it, with the app's real bundle ID and team. Not for running by hand.
set -euo pipefail
cd "$SRCROOT"

# Xcode runs debug builds with its Metal tools in the way: see Cargo.toml.
if [[ "$CONFIGURATION" == Debug ]]; then
    profile=debug features=metal-capture
else
    profile=release features=
fi

# Only what the build needs of what Xcode sets: its hundreds of settings would have Cargo
# and the C compiler build differently from the command line, and everything twice.
made="$(env -i HOME="$HOME" USER="${USER:-}" TMPDIR="${TMPDIR:-/tmp}" LANG=en_US.UTF-8 \
    PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
    DEVELOPER_DIR="$DEVELOPER_DIR" ARCHS="$ARCHS" FEATURES="$features" STORE=1 BUNDLE_DIR="$TARGET_TEMP_DIR/cargo" \
    ./scripts/bundle.sh "$profile" | tail -n 1)"

# Archiving. Nothing that App Review would turn away should get as far as the Organizer.
if [[ "$ACTION" == install ]] && ! ./scripts/audit.sh "$made"; then
    echo "error: scripts/audit.sh found something that App Review would turn away" >&2
    exit 1
fi

mkdir -p "$(dirname "$TARGET_BUILD_DIR/$EXECUTABLE_PATH")"
cp -f "$made/Contents/MacOS/Vinyl Scrobbler" "$TARGET_BUILD_DIR/$EXECUTABLE_PATH"
for key in CFBundleShortVersionString CFBundleVersion; do
    plutil -replace "$key" -string "$(plutil -extract "$key" raw "$made/Contents/Info.plist")" \
        "$TARGET_BUILD_DIR/$INFOPLIST_PATH"
done
if [[ -d "$made.dSYM" ]]; then
    ditto "$made.dSYM" "$DWARF_DSYM_FOLDER_PATH/$DWARF_DSYM_FILE_NAME"
fi
