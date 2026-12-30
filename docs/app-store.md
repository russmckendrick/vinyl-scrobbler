# Releasing to the App Store

Version 2.0 is an update to the app that is already there (`com.russmckendrick.vinyl-scrobbler`,
id 6740146205), so the bundle ID, the team and the name stay as they are. People who update
keep their settings. They also stay signed in, as long as the Last.fm key is the one version 1
had: Last.fm ties a sign-in to the key it was made with, so a new key means everybody signs in
again.

## Before the first release

- **Credentials.** Copy `secrets.env.example` to `secrets.env` and fill in the Consumer Key and
  Secret of the app's entry in Discogs' developer settings, and the Last.fm key and secret. Use
  Discogs' pair and not a personal token, which version 1 had: a token acts as your own Discogs
  account, and anything built into an app can be got out of it.
- **Apple silicon only.** Version 1 also ran on Intel Macs and version 2 does not, so people with
  one are not offered the update. Say so in the app's description as well as in What's New. To
  bring Intel back, run `rustup target add x86_64-apple-darwin` and then the archive script with
  `ARCHS="arm64 x86_64"`, and test the result on an Intel Mac: that build has never been made.
- **App services.** MusicKit and ShazamKit must be on for the App ID in
  [Identifiers](https://developer.apple.com/account/resources/identifiers/list). They were for
  version 1.

## Each release

1. Set `version` in `Cargo.toml`, and raise `packaging/macos/build-number`. App Store Connect
   refuses a build number it has seen; version 1 got to 90, and version 2 starts at 200.
2. Run the checks: `./scripts/check.sh`, and then
   `cargo test --test live -- --ignored --test-threads 1`, which tries the credentials on the
   real Discogs and Last.fm. It only looks things up.
3. Make the archive: `./scripts/archive.sh`. It builds, looks for anything App Review turns
   away (`scripts/audit.sh`), and shows the archive in Xcode's Organizer.
4. In the Organizer choose **Distribute App › App Store Connect**. Xcode signs it with your
   distribution certificate, or offers to make one, and uploads it.
5. Install the build from **TestFlight** and try the four things that only work with the real
   App ID and accounts:
   - it is still signed in after updating from version 1
   - Listen recognises a record, and asks for the microphone the first time
   - artwork arrives from Apple Music, and it asks the first time
   - a track reaches your Last.fm profile
6. Submit it for review.

## What to put in App Store Connect

**What's New**

> Vinyl Scrobbler has been rebuilt from the ground up.
>
> • A new look, with the sleeve at the centre of it. The window takes its colours from the artwork, and the play button is a record that turns while it plays
> • Scrobble All: played a record without the app? Send every track to Last.fm at once
> • Light and dark themes that follow your Mac
> • Sign in to Last.fm in your browser. The app never sees your password
> • Scrobbles made while you're offline are kept, and sent when you're back
> • Pausing no longer starts the track again
> • Track times are filled in from Last.fm when Discogs doesn't have them
> • Search by artist, album, release number or Discogs link
> • Keyboard shortcuts and VoiceOver throughout
>
> Version 2.0 needs a Mac with Apple silicon.

**Notes for the reviewer**

> Vinyl Scrobbler lives in the menu bar: look for the record icon. Its window opens when the app starts.
>
> Signing in needs a Last.fm account. The app opens Last.fm in the browser, where you choose "Yes, allow access". Demo account: [username and password].
>
> To try it: choose Find an Album, search for "Rumours", pick a result and press play. A track is scrobbled halfway through or after four minutes, whichever is sooner.
>
> The microphone is used only on the Listen page, to identify the record that is playing with ShazamKit, and to draw how loud it is while it listens. Nothing is recorded or kept.

**Screenshots.** Version 1's show the old window. `./scripts/screenshots.sh` draws new ones at
2880 × 1800 with made-up records, so there is no artwork to clear.

**Export compliance.** The app has no encryption of its own: it uses macOS for HTTPS. The
Info.plist says so, and App Store Connect does not ask.

**Privacy.** The app has no server and collects nothing. Its answers can stay as they were
unless you want to mention two things in the policy: that sound from the microphone is turned
into a Shazam signature on the Mac to be matched, and that what is played is sent to Last.fm.
