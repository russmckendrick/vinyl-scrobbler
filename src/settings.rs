//! What the app remembers between runs. Version 1's names are kept, in the same places, so
//! that an update finds its settings and stays signed in.

use gpui_kit::{App, Global};
use objc2_foundation::{NSNumber, NSString, NSUserDefaults};

use crate::lastfm::Play;

const BLUR: &str = "blurArtwork";
const NOTIFY: &str = "showNotifications";
const THEME: &str = "themeMode";
const UNSENT: &str = "unsentScrobbles";
/// The name version 1 gave the Last.fm session in the keychain. It gave no service.
const SESSION: &str = "lastfm_session_key";
/// The app's own ID. Builds being tried out have another.
const APP_ID: &str = "com.russmckendrick.vinyl-scrobbler";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme: Theme,
    /// Artwork is shown out of focus.
    pub blur: bool,
    /// Say what is playing in a notification.
    pub notify: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            blur: false,
            notify: true,
        }
    }
}

/// Where things are kept. The demo and the tests keep nothing.
struct Kept {
    settings: Settings,
    on_disk: bool,
}

impl Global for Kept {}

pub fn init(on_disk: bool, cx: &mut App) {
    let settings = if on_disk { load() } else { Settings::default() };
    cx.set_global(Kept { settings, on_disk });
}

fn load() -> Settings {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str;
    let given = |name: &str| defaults.objectForKey(&key(name)).is_some();
    let usual = Settings::default();
    let theme = defaults
        .stringForKey(&key(THEME))
        .map(|name| name.to_string());
    Settings {
        theme: Theme::ALL
            .into_iter()
            .find(|t| Some(t.name()) == theme.as_deref())
            .unwrap_or(usual.theme),
        blur: if given(BLUR) {
            defaults.boolForKey(&key(BLUR))
        } else {
            usual.blur
        },
        notify: if given(NOTIFY) {
            defaults.boolForKey(&key(NOTIFY))
        } else {
            usual.notify
        },
    }
}

pub fn get(cx: &App) -> Settings {
    cx.global::<Kept>().settings
}

pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let kept = cx.global_mut::<Kept>();
    change(&mut kept.settings);
    if kept.on_disk {
        let (settings, defaults) = (kept.settings, NSUserDefaults::standardUserDefaults());
        put_bool(&defaults, BLUR, settings.blur);
        put_bool(&defaults, NOTIFY, settings.notify);
        put_text(&defaults, THEME, settings.theme.name());
    }
    crate::ui::look::apply(cx);
}

fn put_bool(defaults: &NSUserDefaults, name: &str, value: bool) {
    // SAFETY: a number is one of the kinds of value the defaults can hold.
    unsafe {
        defaults.setObject_forKey(Some(&NSNumber::new_bool(value)), &NSString::from_str(name))
    };
}

fn put_text(defaults: &NSUserDefaults, name: &str, value: &str) {
    // SAFETY: a string is one of the kinds of value the defaults can hold.
    unsafe {
        defaults.setObject_forKey(Some(&NSString::from_str(value)), &NSString::from_str(name))
    };
}

/// Plays that Last.fm has not taken yet.
pub fn unsent(cx: &App) -> Vec<Play> {
    if !cx.global::<Kept>().on_disk {
        return Vec::new();
    }
    let kept = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(UNSENT));
    kept.and_then(|json| serde_json::from_str(&json.to_string()).ok())
        .unwrap_or_default()
}

pub fn keep_unsent(plays: &[&Play], cx: &App) {
    if cx.global::<Kept>().on_disk {
        let json = serde_json::to_string(plays).unwrap_or_else(|_| "[]".into());
        put_text(&NSUserDefaults::standardUserDefaults(), UNSENT, &json);
    }
}

/// The Last.fm session, in the login keychain.
pub mod session {
    use core_foundation::data::CFData;
    use security_framework::item::{
        ItemAddOptions, ItemAddValue, ItemClass, ItemSearchOptions, SearchResult,
    };

    use super::{APP_ID, App, Kept, SESSION};

    /// Every app shares the login keychain, so a build being tried out has a name of its
    /// own there. With the real one, signing in or out would take the installed app's
    /// session away.
    pub(super) fn name_for(app: Option<&str>) -> String {
        match app {
            Some(APP_ID) => SESSION.to_owned(),
            _ => format!("{SESSION}.dev"),
        }
    }

    fn name() -> String {
        let id = objc2_foundation::NSBundle::mainBundle().bundleIdentifier();
        name_for(id.map(|id| id.to_string()).as_deref())
    }

    fn ours() -> ItemSearchOptions {
        let mut search = ItemSearchOptions::new();
        search.class(ItemClass::generic_password()).account(&name());
        search
    }

    pub fn load(cx: &App) -> Option<String> {
        #[cfg(debug_assertions)]
        if crate::demo::is_on() {
            return crate::demo::session();
        }
        if !cx.global::<Kept>().on_disk {
            return None;
        }
        let found = ours().load_data(true).limit(1).search().ok()?;
        found.into_iter().find_map(|item| match item {
            SearchResult::Data(data) => String::from_utf8(data).ok().filter(|key| !key.is_empty()),
            _ => None,
        })
    }

    pub fn save(key: &str, cx: &App) {
        if !cx.global::<Kept>().on_disk {
            return;
        }
        forget(cx);
        let data = CFData::from_buffer(key.as_bytes());
        let mut item = ItemAddOptions::new(ItemAddValue::Data {
            class: ItemClass::generic_password(),
            data,
        });
        item.set_account_name(name())
            .set_label("Vinyl Scrobbler: Last.fm");
        if let Err(error) = item.add() {
            // Signed in for now, and asked again next time.
            tracing::error!("the Last.fm session could not be kept: {error}");
        }
    }

    pub fn forget(cx: &App) {
        if cx.global::<Kept>().on_disk {
            // Fails when there is nothing to forget.
            let _ = ours().delete();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If either name changed, everybody who updates from version 1 would be signed out.
    #[test]
    fn only_the_real_app_has_version_ones_session() {
        let info = include_str!("../packaging/macos/Info.plist");
        assert!(info.contains(&format!("<string>{APP_ID}</string>")));
        assert_eq!(session::name_for(Some(APP_ID)), "lastfm_session_key");
        for other in [Some("com.russmckendrick.vinyl-scrobbler.dev"), None] {
            assert_eq!(session::name_for(other), "lastfm_session_key.dev");
        }
    }
}
