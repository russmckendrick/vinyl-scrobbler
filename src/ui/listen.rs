//! Finding out what is playing by listening to it: Shazam names the track, and Last.fm
//! knows the album it is from.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Context, EventEmitter, Role, SharedString, Task, Window, div, px};

use super::motion::{Change, ramp};
use super::{bits, look};
use crate::apple::{self, Fault, Heard};
use crate::assets::{APPLE_MUSIC, SHAZAM};
use crate::discogs::clean_title;
use crate::lastfm;

/// Shazam usually knows within ten seconds, if it is going to.
const PATIENCE: f64 = 25.;
/// Where macOS keeps the switch for the microphone.
const MICROPHONE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";

/// How tall its sheet can be.
pub const TALLEST: f32 = 340.;
/// How tall the title is written, if it is short and if it isn't.
const TITLES: (f32, f32) = (30., 25.);

/// Look for this on Discogs.
pub struct LookFor(pub String);

enum State {
    Idle,
    Listening,
    /// Shazam knows the track; Last.fm is being asked for the album.
    Placing(Heard),
    Found {
        title: String,
        artist: String,
        album: Option<String>,
        page: Option<String>,
    },
    Failed(Fault),
}

pub struct Listen {
    state: State,
    listening: Option<Task<()>>,
    /// It says something new.
    said: Change,
}

impl EventEmitter<LookFor> for Listen {}

impl Listen {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            listening: None,
            said: Change::over(420),
        }
    }

    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.state = State::Listening;
        cx.notify();
        self.listening = Some(cx.spawn(async move |listen, cx| {
            let heard = match apple::listen(PATIENCE).await {
                Ok(heard) => heard,
                Err(fault) => {
                    let _ = listen.update(cx, |listen, cx| listen.show(State::Failed(fault), cx));
                    return;
                }
            };
            // Last.fm knows the track by the name on the record, not by the reissue's.
            let (title, artist) = (clean_title(&heard.title), heard.artist.clone());
            let page = heard.page.clone();
            if listen
                .update(cx, |listen, cx| listen.show(State::Placing(heard), cx))
                .is_err()
            {
                return;
            }
            let found = match lastfm::track(&artist, &title).await {
                Ok(track) => State::Found {
                    title: track.title,
                    artist: track.artist,
                    album: track.album,
                    page,
                },
                // Without the album there is still plenty to search for.
                Err(fault) => {
                    tracing::warn!("Last.fm could not place the track: {fault}");
                    State::Found {
                        title,
                        artist,
                        album: None,
                        page,
                    }
                }
            };
            let _ = listen.update(cx, |listen, cx| listen.show(found, cx));
        }));
    }

    /// Whether there is sound to be seen.
    pub fn is_listening(&self) -> bool {
        matches!(self.state, State::Listening)
    }

    /// Whether the track is known.
    pub fn has_heard(&self) -> bool {
        matches!(self.state, State::Placing(_) | State::Found { .. })
    }

    /// What there is to say, and more about it.
    fn words(&self) -> (String, String) {
        const HEARD: &str = "Turn your music up, or move your Mac nearer.";
        match &self.state {
            State::Idle => ("Ready to listen".into(), HEARD.into()),
            State::Listening => ("Listening…".into(), HEARD.into()),
            State::Placing(heard) => (heard.title.clone(), format!("{}. Finding the album…", heard.artist)),
            State::Found { title, artist, album: Some(album), .. } => (title.clone(), format!("{artist} — {album}")),
            State::Found { title, artist, album: None, .. } => (title.clone(), artist.clone()),
            State::Failed(Fault::NothingFound(_)) => {
                ("Didn’t recognise that".into(), "Turn it up or move your Mac closer to the speakers, then try again.".into())
            }
            State::Failed(Fault::Denied(_)) => (
                "The microphone is off".into(),
                "Turn it on for Vinyl Scrobbler in System Settings, under Privacy & Security. Sound is only used to recognise the music.".into(),
            ),
            State::Failed(Fault::Failed(why)) => ("Couldn’t listen".into(), why.clone()),
        }
    }

    /// How tall the title is written, and how many lines it and what is under it can come to.
    fn lines(&self) -> (f32, f32, f32) {
        let (title, more) = self.words();
        let lines = |text: &str, across: usize, most| {
            text.chars().count().div_ceil(across).min(most) as f32
        };
        // As many letters as there is room for across the smallest window.
        if title.chars().count() <= 21 {
            (TITLES.0, 1., lines(&more, 52, 4))
        } else {
            (TITLES.1, lines(&title, 25, 2), lines(&more, 52, 4))
        }
    }

    fn buttons(&self) -> usize {
        match self.state {
            State::Listening | State::Placing(_) => 0,
            State::Found { .. } | State::Failed(Fault::Denied(_)) => 2,
            State::Failed(_) | State::Idle => 1,
        }
    }

    /// How tall its sheet has to be.
    pub fn sheet(&self) -> f32 {
        let (size, title, more) = self.lines();
        let words = size * 1.2 * title + 6. + 22. * more;
        (24. + words + 18. + 60. * self.buttons() as f32 + 42.).min(TALLEST)
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if self.listening.take().is_some() && matches!(self.state, State::Listening) {
            apple::stop_listening();
        }
        // What it says stays while the page goes.
        cx.notify();
    }

    fn show(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        self.said.set_off(cx);
        cx.notify();
    }
}

impl Render for Listen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.said.is_on(cx) {
            window.request_animation_frame();
        }
        let said = ramp(self.said.along(cx), 0.15, 1.);
        let (line, more) = self.words();
        let look_for = match &self.state {
            State::Found {
                title,
                artist,
                album,
                ..
            } => Some(format!("{artist} - {}", album.as_ref().unwrap_or(title))),
            _ => None,
        };
        let pill = |id: &'static str, label: &'static str| bits::pill(id).label(label).w_full();
        let again = |label: &'static str, cx: &mut Context<Self>| {
            pill("listen-again", label).on_click(cx.listener(|listen, _, _, cx| listen.start(cx)))
        };
        let buttons: Vec<Button> = match &self.state {
            State::Listening | State::Placing(_) => Vec::new(),
            State::Found { .. } => look_for
                .map(|text| {
                    pill("look-for", "Find on Discogs")
                        .primary()
                        .icon(IconName::Search)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(LookFor(text.clone()))))
                })
                .into_iter()
                .chain([again("Listen Again", cx)])
                .collect(),
            State::Failed(Fault::Denied(_)) => vec![
                pill("open-settings", "Open System Settings")
                    .primary()
                    .on_click(|_, _, cx| cx.open_url(MICROPHONE)),
                again("Try Again", cx),
            ],
            State::Failed(_) => vec![again("Try Again", cx).primary()],
            State::Idle => vec![again("Listen", cx).primary()],
        };
        let page = match &self.state {
            State::Placing(heard) => heard.page.clone(),
            State::Found { page, .. } => page.clone(),
            _ => None,
        };
        let (size, most, _) = self.lines();
        let line = SharedString::from(line);
        let p = look::palette(cx);
        v_flex().size_full().child(div().flex_1()).child(
            bits::on_sheet(self.sheet())
                .opacity(said)
                .child(
                    bits::title("heard", line.clone(), size)
                        .role(Role::Status)
                        .aria_label(line)
                        .line_clamp(most as usize),
                )
                .child(
                    div()
                        .pt(px(6.))
                        .line_height(px(22.))
                        .text_color(p.muted)
                        .line_clamp(4)
                        .child(SharedString::from(more)),
                )
                .child(div().flex_1())
                .child(v_flex().w_full().flex_none().gap(px(10.)).children(buttons))
                .child(
                    h_flex()
                        .w_full()
                        .flex_none()
                        .justify_center()
                        .gap(px(16.))
                        .pt(px(12.))
                        .pb(px(16.))
                        .child(bits::by(SHAZAM, "Music recognition by Shazam", cx))
                        .children(page.map(|page| {
                            let name = "Listen on Apple Music";
                            bits::opens(bits::by(APPLE_MUSIC, name, cx), "apple-music", name, page)
                        })),
                ),
        )
    }
}
