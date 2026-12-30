//! The pictures the interface is drawn with: the record, the few icons it uses, and what
//! the Kit's own components need.

use std::borrow::Cow;

use gpui_kit::assets::Assets;
use gpui_kit::{AssetSource, Result, SharedString};

/// Our own drawings, under the names that the Kit knows its icons by, so that its components
/// are drawn with them too.
macro_rules! own {
    ($($name:literal),* $(,)?) => {
        const OWN: &[(&str, &[u8])] = &[$((
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../assets/icons/", $name, ".svg")),
        )),*];
    };
}

own!(
    "search",
    "mic",
    "settings",
    "chevron-left",
    "chevron-right",
    "arrow-right",
    "arrow-up-right",
    "check",
    "clock",
    "triangle-alert",
    "music",
    "audio-lines",
    "disc-3",
    "log-out",
    "user",
    "bell",
    "contrast",
    "blend",
    "info",
    "close",
    "loader",
);

/// An icon in colours of its own, for a light page and for a dark one.
#[derive(Clone, Copy)]
pub struct Picture {
    pub light: &'static str,
    pub dark: &'static str,
}

/// Ours, which scripts/icons.py draws with the app's icon.
pub const LOGO: Picture = Picture {
    light: "icons/logo-light.png",
    dark: "icons/logo-dark.png",
};
pub const PADLOCK: Picture = Picture {
    light: "icons/padlock-light.png",
    dark: "icons/padlock-dark.png",
};

// Other companies' own, which aren't ours to change. Where each is from, and what its owner
// asks, is in assets/brands/README.md.
pub const LASTFM: Picture = Picture {
    light: "brands/lastfm.png",
    dark: "brands/lastfm.png",
};
pub const DISCOGS: Picture = Picture {
    light: "brands/discogs-light.png",
    dark: "brands/discogs-dark.png",
};
pub const APPLE_MUSIC: Picture = Picture {
    light: "brands/apple-music-light.png",
    dark: "brands/apple-music-dark.png",
};
pub const SHAZAM: Picture = Picture {
    light: "brands/shazam.png",
    dark: "brands/shazam.png",
};

pub const SHEEN: &str = "icons/record-sheen.svg";
pub const BUTTON_GROOVES: &str = "icons/button-grooves.svg";
pub const BUTTON_LABEL: &str = "icons/button-label.svg";
pub const PLAY: &str = "icons/play.svg";
pub const PAUSE: &str = "icons/pause.svg";
pub const PREVIOUS: &str = "icons/previous.svg";
pub const NEXT: &str = "icons/next.svg";

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let own: &[u8] = match path {
            SHEEN => include_bytes!("../assets/icons/record-sheen.svg"),
            BUTTON_GROOVES => include_bytes!("../assets/icons/button-grooves.svg"),
            BUTTON_LABEL => include_bytes!("../assets/icons/button-label.svg"),
            PLAY => include_bytes!("../assets/icons/play.svg"),
            PAUSE => include_bytes!("../assets/icons/pause.svg"),
            PREVIOUS => include_bytes!("../assets/icons/previous.svg"),
            NEXT => include_bytes!("../assets/icons/next.svg"),
            "icons/logo-light.png" => include_bytes!("../assets/icons/logo-light.png"),
            "icons/logo-dark.png" => include_bytes!("../assets/icons/logo-dark.png"),
            "icons/padlock-light.png" => include_bytes!("../assets/icons/padlock-light.png"),
            "icons/padlock-dark.png" => include_bytes!("../assets/icons/padlock-dark.png"),
            "brands/lastfm.png" => include_bytes!("../assets/brands/lastfm.png"),
            "brands/shazam.png" => include_bytes!("../assets/brands/shazam.png"),
            "brands/discogs-light.png" => include_bytes!("../assets/brands/discogs-light.png"),
            "brands/discogs-dark.png" => include_bytes!("../assets/brands/discogs-dark.png"),
            "brands/apple-music-light.png" => {
                include_bytes!("../assets/brands/apple-music-light.png")
            }
            "brands/apple-music-dark.png" => {
                include_bytes!("../assets/brands/apple-music-dark.png")
            }
            _ => match OWN.iter().find(|(name, _)| *name == path) {
                Some((_, icon)) => icon,
                None => return Assets.load(path),
            },
        };
        Ok(Some(Cow::Borrowed(own)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names = Assets.list(path)?;
        names.extend(
            [
                SHEEN,
                BUTTON_GROOVES,
                BUTTON_LABEL,
                PLAY,
                PAUSE,
                PREVIOUS,
                NEXT,
            ]
            .into_iter()
            .chain(OWN.iter().map(|(name, _)| *name))
            .filter(|name| name.starts_with(path))
            .map(Into::into),
        );
        Ok(names)
    }
}
