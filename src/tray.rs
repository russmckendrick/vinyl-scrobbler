//! The icon in the menu bar and its menu.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Something chosen from the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Toggle,
    Next,
    LoadAlbum,
    Listen,
    Window,
    Settings,
    About,
    Quit,
}

impl Choice {
    const ALL: [Self; 8] = [
        Self::Toggle,
        Self::Next,
        Self::LoadAlbum,
        Self::Listen,
        Self::Window,
        Self::Settings,
        Self::About,
        Self::Quit,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Toggle => "toggle",
            Self::Next => "next",
            Self::LoadAlbum => "load",
            Self::Listen => "listen",
            Self::Window => "window",
            Self::Settings => "settings",
            Self::About => "about",
            Self::Quit => "quit",
        }
    }
}

/// What the menu has to say for itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The track on the deck.
    pub track: Option<String>,
    pub playing: bool,
    pub has_next: bool,
    pub window_open: bool,
}

pub struct Tray {
    icon: TrayIcon,
    track: MenuItem,
    toggle: MenuItem,
    next: MenuItem,
    window: MenuItem,
    shown: Status,
}

impl Tray {
    /// Adds the icon. Must be called on the main thread, once the app has started.
    pub fn new(choices: async_channel::Sender<Choice>) -> Result<Self> {
        let item = |choice: Choice, text: &str| MenuItem::with_id(choice.id(), text, true, None);
        let track = MenuItem::new("Nothing on the deck", false, None);
        let toggle = MenuItem::with_id(Choice::Toggle.id(), "Play", false, None);
        let next = MenuItem::with_id(Choice::Next.id(), "Next Track", false, None);
        let window = item(Choice::Window, "Show Player");
        let line = PredefinedMenuItem::separator;
        let menu = Menu::with_items(&[
            &track,
            &toggle,
            &next,
            &line(),
            &item(Choice::LoadAlbum, "Load Album…"),
            &item(Choice::Listen, "Listen…"),
            &line(),
            &window,
            &item(Choice::Settings, "Settings…"),
            &item(Choice::About, "About Vinyl Scrobbler"),
            &line(),
            &item(Choice::Quit, "Quit"),
        ])
        .context("the menu could not be made")?;

        // This runs inside AppKit's own event handling, so it only passes the choice on.
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(choice) = Choice::ALL
                .into_iter()
                .find(|choice| event.id() == choice.id())
            {
                let _ = choices.try_send(choice);
            }
        })));
        let icon = TrayIconBuilder::new()
            .with_tooltip("Vinyl Scrobbler")
            .with_icon_templated(draw(false)?)
            .with_menu(Box::new(menu))
            .build()
            .context("the menu bar icon could not be added")?;
        Ok(Self {
            icon,
            track,
            toggle,
            next,
            window,
            shown: Status::default(),
        })
    }

    pub fn show(&mut self, status: Status) {
        if status == self.shown {
            return;
        }
        let track = status.track.as_deref().unwrap_or("Nothing on the deck");
        // An ampersand in a menu underlines the next letter unless there are two.
        self.track.set_text(shorten(track, 48).replace('&', "&&"));
        self.toggle
            .set_text(if status.playing { "Pause" } else { "Play" });
        self.toggle.set_enabled(status.track.is_some());
        self.next.set_enabled(status.has_next);
        self.window.set_text(if status.window_open {
            "Hide Player"
        } else {
            "Show Player"
        });
        if status.playing != self.shown.playing {
            let drawn = draw(status.playing)
                .and_then(|icon| Ok(self.icon.set_icon_templated(Some(icon))?));
            if let Err(error) = drawn {
                tracing::warn!("the menu bar icon could not be redrawn: {error:#}");
            }
        }
        self.shown = status;
    }
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most - 1).collect();
    format!("{}…", kept.trim_end())
}

fn draw(playing: bool) -> Result<Icon> {
    const SIZE: u32 = 44;
    Icon::from_rgba(record(SIZE, playing), SIZE, SIZE)
        .context("the menu bar icon could not be drawn")
}

/// A record, in black with its shape in the alpha, for macOS to colour to suit the menu
/// bar. It is the sun and the grooves of the app's own icon: lines when it is still, and
/// solid with the grooves cut out of it when it is playing.
pub fn record(size: u32, playing: bool) -> Vec<u8> {
    let (middle, scale) = (size as f32 / 2., size as f32 / 22.);
    // How much of a pixel lies between two circles, with a soft edge one pixel wide.
    let ring = |r: f32, inner: f32, outer: f32| {
        let edge = |distance: f32| (distance + 0.5).clamp(0., 1.);
        edge(outer * scale - r) * edge(r - inner * scale)
    };
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
            let r = dx.hypot(dy);
            let alpha = if playing {
                ring(r, -1., 9.2) - ring(r, 3.5, 4.8) - ring(r, 6.6, 7.2) * 0.7
            } else {
                ring(r, -1., 2.7)
                    .max(ring(r, 4.8, 5.9))
                    .max(ring(r, 8.1, 9.2))
            };
            pixels.extend_from_slice(&[0, 0, 0, (alpha * 255.).round() as u8]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        assert_eq!(shorten("Short", 10), "Short");
        assert_eq!(shorten("Señor, a long one", 7), "Señor,…");
    }

    #[test]
    fn a_playing_record_is_solid_and_a_still_one_is_not() {
        let filled = |playing| {
            record(44, playing)
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 200)
                .count()
        };
        assert!(
            filled(true) > filled(false) * 5 / 4,
            "{} and {}",
            filled(true),
            filled(false)
        );
        // The corners are clear.
        assert_eq!(record(44, true)[3], 0);
    }
}
