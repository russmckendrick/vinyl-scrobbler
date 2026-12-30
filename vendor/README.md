# Vendored crates

`gpui_platform_macos` is GPUI's macOS backend, as published on crates.io, with the private
AppKit calls taken out. App Review rejects apps that make them, whether the call is in the
app's own code or in its framework: that is what happened to Electron apps in 2019.

| Private | What it is replaced with |
| --- | --- |
| `_opaqueRectForWindowMoveWhenInTitlebar` | `mouseDownCanMoveWindow` |
| `_windowRestorationOptions`, `NSWindowRestorationOptions` | Nothing: a window comes back to the Space in front |
| `_zoomFill:` | `zoom:` |
| `_windowResizeNorthWestSouthEastCursor`, `_windowResizeNorthEastSouthWestCursor` | `frameResizeCursorFromPosition:inDirections:`, public since macOS 15 |

Don't edit the copy. Change `patches/gpui_platform_macos/`, then make the copy again:

```sh
sh scripts/vendor.sh gpui_platform_macos 0.3.0
```

## Moving to a new GPUI

1. Raise `gpui-kit` and `gpui_platform` in `Cargo.toml`, and see which `gpui_platform_macos`
   version they bring.
2. Run `scripts/vendor.sh` with that version. If the patch no longer applies, bring it up to
   date by hand.
3. Look for private calls that are new: `grep -rnE 'sel!\(_|, _[a-z]+[A-Z]' vendor/gpui_platform_macos/src`.
4. Build the app and run `scripts/audit.sh` on it, which looks through the finished binary.
