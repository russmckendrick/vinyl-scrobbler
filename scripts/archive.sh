#!/usr/bin/env bash
# Makes an archive for the App Store and shows it in Xcode's Organizer, which signs it,
# checks it and uploads it. Uploads nothing itself.
#
#   ./scripts/archive.sh
#
# Environment:
#   ARCHS        Defaults to "arm64": version 2 is for Apple silicon only.
#   ARCHIVE_DIR  Where to put it, without showing it in the Organizer.
set -euo pipefail
cd "$(dirname "$0")/.."

for name in DISCOGS_CONSUMER_KEY DISCOGS_CONSUMER_SECRET LASTFM_API_KEY LASTFM_API_SECRET; do
    if [[ -z "${!name:-}" ]] && ! grep -qE "^$name=.+" secrets.env 2>/dev/null; then
        echo "$name is not set. Copy secrets.env.example to secrets.env and fill it in." >&2
        exit 1
    fi
done

app="$(STORE=1 ARCHS="${ARCHS:-arm64}" FEATURES= ./scripts/bundle.sh release | tail -n 1)"
./scripts/audit.sh "$app"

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
		<string>-</string>
		<key>Team</key>
		<string>478SKTUXHT</string>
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
