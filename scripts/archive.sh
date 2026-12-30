#!/usr/bin/env bash
# Makes an archive for the App Store and shows it in Xcode's Organizer, which signs it,
# checks it and uploads it. Uploads nothing itself.
#
#   ./scripts/archive.sh
#
# Environment:
#   ARCHS        Defaults to "arm64": version 2 is for Apple silicon only.
#   ARCHIVE_DIR  Where to put it, without showing it in the Organizer.
#   SIGN_IDENTITY  Defaults to "Apple Development". The Organizer takes the team from the
#                signature, and will not upload an archive without one. It signs the app again
#                for the App Store.
set -euo pipefail
cd "$(dirname "$0")/.."

team=478SKTUXHT
app="$(STORE=1 ARCHS="${ARCHS:-arm64}" FEATURES= SIGN_IDENTITY="${SIGN_IDENTITY:-Apple Development}" \
    ./scripts/bundle.sh release | tail -n 1)"
./scripts/audit.sh "$app"

signature="$(codesign -dvv "$app" 2>&1)"
if ! grep -qx "TeamIdentifier=$team" <<<"$signature"; then
    echo "The app is not signed by team $team, so the Organizer would not upload it." >&2
    echo "Set SIGN_IDENTITY to one of that team's: security find-identity -v -p codesigning" >&2
    exit 1
fi
signer="$(sed -n 's/^Authority=//p' <<<"$signature" | head -n 1)"

read_app() { plutil -extract "$1" raw "$app/Contents/Info.plist"; }
version="$(read_app CFBundleShortVersionString)"
build="$(read_app CFBundleVersion)"
folder="${ARCHIVE_DIR:-$HOME/Library/Developer/Xcode/Archives/$(date +%Y-%m-%d)}"
archive="$folder/Vinyl Scrobbler $version ($build).xcarchive"
if [[ -e "$archive" ]]; then
    echo "There is already an archive of $version ($build): $archive" >&2
    echo "Raise packaging/macos/build-number, or remove the archive." >&2
    exit 1
fi

mkdir -p "$archive/Products/Applications" "$archive/dSYMs"
ditto "$app" "$archive/Products/Applications/Vinyl Scrobbler.app"
ditto "$app.dSYM" "$archive/dSYMs/Vinyl Scrobbler.app.dSYM"
architectures="$(for arch in $(lipo -archs "$app/Contents/MacOS/Vinyl Scrobbler"); do printf '<string>%s</string>' "$arch"; done)"
cat > "$archive/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>ApplicationProperties</key>
	<dict>
		<key>ApplicationPath</key>
		<string>Applications/Vinyl Scrobbler.app</string>
		<key>Architectures</key>
		<array>$architectures</array>
		<key>CFBundleIdentifier</key>
		<string>$(read_app CFBundleIdentifier)</string>
		<key>CFBundleShortVersionString</key>
		<string>$version</string>
		<key>CFBundleVersion</key>
		<string>$build</string>
		<key>SigningIdentity</key>
		<string>$signer</string>
		<key>Team</key>
		<string>$team</string>
	</dict>
	<key>ArchiveVersion</key>
	<integer>2</integer>
	<key>CreationDate</key>
	<date>$(date -u +%Y-%m-%dT%H:%M:%SZ)</date>
	<key>Name</key>
	<string>Vinyl Scrobbler</string>
	<key>SchemeName</key>
	<string>Vinyl Scrobbler</string>
</dict>
</plist>
PLIST
plutil -lint -s "$archive/Info.plist"

echo "Archived to $archive"
[[ -n "${ARCHIVE_DIR:-}" ]] || open "$archive"
