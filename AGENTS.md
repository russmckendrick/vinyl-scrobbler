# AGENTS.md

Vinyl Scrobbler is a macOS menu bar app that scrobbles vinyl records to Last.fm. It is one Rust package built on GPUI Kit, sold as an update to the SwiftUI app that was version 1. The module list is at the top of `src/lib.rs`.

## Checks

- Before finishing a change, run `./scripts/check.sh`: formatting, clippy, tests, and that `vendor/` matches its patches.
- After a visual change, draw every screen and look: `VINYL_SNAPSHOTS=target/snapshots cargo test --test snapshots`. Add `VINYL_COVER=some.jpg` to see the player in that sleeve's colours.
- After changing how anything moves, film it and look at the frames: `VINYL_FILM=target/film cargo test --test snapshots`.
- To try the real app, sandboxed: `FEATURES=driver ./scripts/bundle.sh debug`, then run it with `VINYL_DEMO=1` (or `VINYL_DEMO=signed-out`). `GPUI_KIT_DRIVER=stdin` lets a script click, type and take pictures. GPUI stops drawing a window that is covered, so start it with `open` to see it move.

## Rules that aren't obvious

- **Xcode only wraps `scripts/bundle.sh`.** `Vinyl Scrobbler.xcodeproj` runs `scripts/xcode.sh` in place of compiling, then adds the icon and signs. The version comes from `Cargo.toml` and `packaging/macos/build-number`, not from Xcode, and its builds have the app's real bundle ID, so they share the installed app's settings.
- **No private AppKit.** App Review rejects it. GPUI's macOS backend is patched for this in `vendor/`; read `vendor/README.md` before touching GPUI's version. `scripts/audit.sh` checks the finished app.
- **What version 1 left behind must still be found.** The bundle ID, the UserDefaults names and the keychain item in `src/settings.rs` can't change, or people who update are signed out.
- **The demo answers in place of the network.** `src/demo.rs` stands in for Discogs and Last.fm at the HTTP layer, for tests, snapshots and store screenshots. Tests must not reach the network, the keychain or the user's settings. Release builds leave it out, and the audit checks.
- **The icons are our own**, in `assets/icons`, under the names the Kit knows its icons by, so its components use them too. Draw a new one in the same way: solid, rounded, with the quieter part see-through. The app's icon is drawn by `scripts/icons.py`, light and dark for macOS 26 and later and one for macOS 15, and the menu bar's by `src/tray.rs`. Run the script again after changing `AppIcon.icon`: what it compiles is kept in the repository.
- **Motion is worked out from the time** in `src/ui/motion.rs`, and a frame is asked for only while something is on its way. Don't use the Kit's own animations for a transition: one inside another starts again with it. A paused or idle window should use no CPU.
- **Nothing just goes.** The scene's picture shrinks into what the next page has at the top (`hero` in `src/ui/mod.rs`), what is on a sheet moves with the sheet, and the search field is one thing that two pages share. A page that is leaving is drawn as it was until it has faded.
- **The deck is told the time.** `src/deck.rs` never reads a clock, so a whole album can be tested in a moment. `demo::pass` moves time on for everything else.
- **A scrobble is dated from when the track began**, and is counted once however often the track is paused.
- **Colours come from `src/ui/look.rs`**, which takes two from the sleeve, one for the hood and the accent and one for everything under the hood, and makes them readable. A test checks the contrast of every one.
- **A record is chosen over its grooves** (`src/ui/scene.rs`): the opening page, Find an Album and Listen. The scene draws the sun, the lines and the sheet, and a page only puts its things on the sheet, so tell the scene how tall that has to be. These pages keep the app's own colours whatever record is on. The lines ripple with the microphone's level (`src/ui/levels.rs`), and stay still for anybody who asks for less motion.
- **Networking goes through NSURLSession** (`src/http.rs`), so the app has no encryption of its own to declare. Don't add an HTTP or TLS crate.
- **Swift is only for what has no other way in**: MusicKit and ShazamKit, in `native/AppleServices.swift`. Neither works in a build without the real App ID, so the app carries on without them.
- **Never print or commit credentials.** They come from `secrets.env`, which git ignores.
- **Discogs' notice stays** on the About page and in the README, and "Data provided by Discogs" stays beside a record, linked to its page. Their terms ask for it. Apple's ask for the link to Apple Music where Listen shows what Shazam heard. Other companies' icons are in `assets/brands`, whose README says what each owner asks.
- Clickable elements need an ID, an accessibility label and `.test_support()`.

## Source control

- Stage files by name. Commit, push and tag only when Russ asks.
- Leave the version in `Cargo.toml` and `packaging/macos/build-number` alone unless asked to prepare a release.
