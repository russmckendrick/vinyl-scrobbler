#!/usr/bin/env bash
# Looks through a built app for what App Review turns away: private API above all, which
# is how Electron apps came to be rejected. Fails if it finds any.
#
#   ./scripts/audit.sh "target/bundle/release/Vinyl Scrobbler.app"
set -uo pipefail

app="$1"
executable="$app/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$app/Contents/Info.plist")"
plist() { plutil -extract "$1" raw "$app/Contents/Info.plist" 2>/dev/null; }
faults=0
report() {
    if [[ -n "$2" ]]; then
        echo "✗ $1"
        echo "$2" | sort -u | head -n 20 | sed 's/^/    /'
        faults=$((faults + 1))
    else
        echo "✓ $1"
    fi
}

symbols="$(nm -u -arch all "$executable" 2>/dev/null)"
# Method names in the Objective-C sections, and names that are looked up as text.
texts="$(strings -a -n 6 "$executable")"

report "links only public frameworks" \
    "$(otool -L "$executable" | tail -n +2 | awk '{print $1}' | grep -vE '^(/System/Library/Frameworks/|/usr/lib/)' | grep -v ':$')"
report "calls no private window server functions" "$(grep -oE '_(CGS|SLS|CPS)[A-Z][A-Za-z]+' <<<"$symbols")"
report "names none in text either" "$(grep -oE '^(CGS|SLS)[A-Z][A-Za-z]{4,}$' <<<"$texts")"
# The private methods GPUI used until they were patched out. See vendor/README.md.
report "has GPUI's private calls patched out" \
    "$(grep -oE '_(opaqueRectForWindowMove|windowRestorationOptions|zoomFill|windowResizeNorth)[A-Za-z]*|NSWindowRestorationOptions' <<<"$texts")"
# Any others: a private method's name starts with an underscore. What is left out is the
# compilers' own names, and Rust's text, which it runs together into very long words.
report "sends no private messages" \
    "$(grep -E '^_[a-z][A-Za-z]{4,58}(:([A-Za-z]+:)*)?$' <<<"$texts" | grep -E '[a-z][A-Z]|:' | grep -vE '^_(swift|dispatch|dyld|objc|os|tlv|main|mh|rust)[A-Z_]?')"
# `_NSRange` is what the public NSRange is called in a method's description.
report "looks up no private classes" "$(grep -E '^(_NS|_UI|_CA|NSCG|NSTheme)[A-Za-z]+$' <<<"$texts" | grep -vx _NSRange)"
report "brings no TLS of its own" "$(grep -oE '(rustls|ring|openssl|boring|aws-lc)[-_][a-z0-9.]+/src' <<<"$texts")"
report "has no development driver" "$(grep -oE 'GPUI_KIT_DRIVER' <<<"$texts")"
report "has no demo" "$(grep -oE 'demo\.invalid' <<<"$texts")"
report "gives away no home folder" "$(grep -oE "$HOME/[A-Za-z0-9./_-]+" <<<"$texts" | head -n 5)"

entitled() { codesign -d --entitlements - --xml "$app" 2>/dev/null | plutil -extract "${1//./\\.}" raw - 2>/dev/null; }
report "is sandboxed" "$([[ "$(entitled com.apple.security.app-sandbox)" == true ]] || echo "no app-sandbox entitlement")"
report "is signed for the hardened runtime" "$([[ "$(codesign -dv "$app" 2>&1)" == *flags=*runtime* ]] || echo "no runtime flag")"
for key in NSMicrophoneUsageDescription NSAppleMusicUsageDescription LSApplicationCategoryType ITSAppUsesNonExemptEncryption; do
    report "has $key" "$([[ -n "$(plist $key)" ]] || echo missing)"
done
report "supports the same macOS as it says" \
    "$(vtool -show-build "$executable" | awk '/minos/ {print $2}' | sort -u | grep -vx "$(plist LSMinimumSystemVersion)")"
report "has a 1024 pixel icon" \
    "$([[ "$(sips -g pixelWidth "$app/Contents/Resources/AppIcon.icns" | awk '/pixelWidth/ {print $2}')" -ge 1024 ]] || echo "largest is smaller")"
drawn="$(assetutil --info "$app/Contents/Resources/Assets.car" 2>/dev/null)"
report "has a light and a dark icon" \
    "$([[ "$(plist CFBundleIconName)" == AppIcon && "$drawn" == *NSAppearanceNameAqua* && "$drawn" == *NSAppearanceNameDarkAqua* ]] || echo "run scripts/icons.py")"

echo
echo "$(plist CFBundleShortVersionString) ($(plist CFBundleVersion)) for $(lipo -archs "$executable"), $(du -sh "$app" | cut -f1)"
[[ $faults -eq 0 ]] || { echo "$faults to look into."; exit 1; }
