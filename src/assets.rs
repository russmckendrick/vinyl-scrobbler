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
    "globe",
    "lock",
    "close",
    "loader",
);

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
