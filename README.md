# Vinyl Scrobbler

A simple macOS application to scrobble vinyl records to Last.fm, now on the Mac App Store ...

[![Download on the App Store](https://toolbox.marketingtools.apple.com/api/v2/badges/download-on-the-app-store/black/en-us?releaseDate=1736380800)](https://apps.apple.com/gb/app/vinyl-scrobbler/id6740146205?mt=12&itscg=30200&itsct=apps_box_badge&mttnsubad=6740146205)

## About

Vinyl Scrobbler lives in your menu bar. Find the record you're about to play on Discogs, or let the app listen to it, press play as the needle drops, and each track is scrobbled to Last.fm as the record goes round.

See https://www.instagram.com/reel/DCzAQBuSGUt/?igsh=eTJrY2xjd2F2OWpw for why I created it.

## Features

- Find an album on Discogs by artist, title, release number or link
- Listen to what's playing and work out which album it is, with Shazam
- "Now Playing" on Last.fm, and a scrobble halfway through each track or after four minutes
- **Scrobble All**, at the end of the tracks, for a record you have played without the app
- Tracks grouped by side, with a tick for each one scrobbled
- Track lengths from Discogs, borrowed from the CD or from Last.fm where the record has none
- Artwork from Apple Music, Last.fm or Discogs, which also gives the window its colours
- Scrobbles made while you're offline are kept, and sent later
- Light and dark themes, notifications, and artwork that can be blurred

## Requirements

- A Mac with Apple silicon (M1 or later)
- macOS 15 or later
- A Last.fm account

## Getting started

1. Install it from the [App Store](https://apps.apple.com/gb/app/vinyl-scrobbler/id6740146205?mt=12&itscg=30200&itsct=apps_box_badge&mttnsubad=6740146205).
2. Open **Settings** from the record in the menu bar, and choose **Sign In with Last.fm**. Your browser asks whether to allow the app. If you used version 1, you are signed in already.
3. Type what you are about to play, or press **Listen**. Then press the small record to play when the needle drops.

| Shortcut | |
| --- | --- |
| Space | Play or pause |
| ⌘← ⌘→ | Previous or next track |
| ⌘L | Find an album |
| ⇧⌘L | Listen |
| ⌘, | Settings |
| ⌘W | Close the window. The record plays on |

## Building it

The app is written in Rust with [GPUI Kit](https://github.com/longbridge/gpui-kit), and a little Swift for Apple Music and Shazam. You need [Rust](https://rustup.rs) and Xcode's command line tools.

```sh
VINYL_DEMO=1 cargo run      # with made-up records, and no accounts
cp secrets.env.example secrets.env   # then add your own Discogs and Last.fm keys
./scripts/bundle.sh         # the real app, in target/bundle/release
```

Or open `Vinyl Scrobbler.xcodeproj` in Xcode, which builds the same thing and signs it. You will need to choose your own team there.

[AGENTS.md](AGENTS.md) says how it fits together, and [docs/app-store.md](docs/app-store.md) how it is released.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

## License

MIT License

This application uses Discogs' API but is not affiliated with, sponsored or endorsed by Discogs. 'Discogs' is a trademark of Zink Media, LLC.

## Author

Created by Russ McKendrick

GitHub: [https://github.com/russmckendrick/vinyl-scrobbler](https://github.com/russmckendrick/vinyl-scrobbler)
