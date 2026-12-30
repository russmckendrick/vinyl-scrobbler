//! The player: the record, what is playing, and the tracks.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, Role, SharedString, TestSupportExt as _, Window, div,
    linear_color_stop, linear_gradient, px,
};

use super::waveform::{Stance, waveform};
use super::{ABOVE, PlayerWindow, bits, look, record, scene};
use crate::album::{Album, Length, Track, clock, side};
use crate::assets::{NEXT, PREVIOUS};
use crate::deck::{Now, scrobble_point};
use crate::player::{Mark, Player, byline};
use crate::settings;

/// How far under the cover the tracks start.
pub const UNDER_COVER: f32 = 183.;
/// How tall the waveform is, and the line under it.
const WAVEFORM: f32 = 66.;
const UNDER_WAVEFORM: f32 = 18.;

/// The tracks with the name of each side or disc in front of its first.
enum Line {
    Side(String),
    Track(usize),
}

fn lines(tracks: &[Track]) -> Vec<Line> {
    let mut lines = Vec::with_capacity(tracks.len() + 4);
    let mut last = None;
    for (index, track) in tracks.iter().enumerate() {
        let side = side(&track.position);
        if side != last {
            lines.extend(side.clone().map(Line::Side));
            last = side;
        }
        lines.push(Line::Track(index));
    }
    lines
}

/// Where a track is in the list, headings and all.
pub fn row_of(tracks: &[Track], track: usize) -> usize {
    lines(tracks)
        .iter()
        .position(|line| matches!(line, Line::Track(index) if *index == track))
        .unwrap_or(0)
}

/// What to say about the track's scrobble, under the waveform.
fn status(player: &Player) -> (Option<IconName>, String) {
    let deck = player.deck();
    let Some(track) = deck.track() else {
        return (None, String::new());
    };
    match player.mark(deck.at()) {
        Some(Mark::Scrobbled) => return (Some(IconName::Check), "Scrobbled".into()),
        Some(Mark::Waiting) => return (Some(IconName::Clock), "Waiting to scrobble".into()),
        Some(Mark::Refused) => {
            return (
                Some(IconName::TriangleAlert),
                "Last.fm didn’t take this one".into(),
            );
        }
        None => {}
    }
    let text = match scrobble_point(track.length) {
        None => "Too short to scrobble".into(),
        Some(point) if deck.is_under_way() => format!("Scrobbles at {}", clock(point)),
        Some(_) => "Ready to play".into(),
    };
    (None, text)
}

impl PlayerWindow {
    pub(super) fn deck(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let side = record::cover_in(window.viewport_size().height.into());
        let player = self.player.read(cx);
        let (Some(album), Some(track)) = (player.album(), player.deck().track()) else {
            return div().into_any_element();
        };
        let (album, track) = (album.clone(), track.clone());
        let title = format!("Artwork for {} by {}", album.title, album.artist);
        let cover = record::Cover {
            sleeve: self.sleeve.as_ref(),
            was: self.sleeve_was.as_ref(),
            dressed: self.dressed.eased(cx),
            near: self.awake.value(cx),
            title: title.into(),
            blur: settings::get(cx).blur,
            side,
        };
        // The scene has it until it gets here.
        let there = !self.scene.is_shown(cx);
        let (seen, down) = self.enter(0, cx);
        let cover = record::cover(cover, cx);
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .w_full()
                    .flex_none()
                    .justify_center()
                    .pt(px(ABOVE))
                    .pb_5()
                    .relative()
                    .top(px(if there { down } else { 0. }))
                    .opacity(if there { seen } else { 0. })
                    .child(cover),
            )
            .child(self.now(&track, &album, cx))
            .child(self.transport(&track, cx))
            .child(self.track_list(&album, window.viewport_size().height.into(), cx))
            .into_any_element()
    }

    /// The track that is on, and the album it is from.
    fn now(&self, track: &Track, album: &Album, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let line = SharedString::from(byline(track, album));
        let now = v_flex()
            .relative()
            .w_full()
            .flex_none()
            .items_center()
            .px_6()
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .max_w_full()
                    .text_size(px(27.))
                    .line_height(px(34.))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(SharedString::from(track.title.clone())),
            )
            .child(
                h_flex()
                    .max_w_full()
                    .min_w_0()
                    .gap_1()
                    .text_sm()
                    .text_color(p.muted)
                    .child(div().id("byline").min_w_0().truncate().child(line))
                    .children(album.url.clone().map(|url| {
                        Button::new("discogs")
                            .ghost()
                            .xsmall()
                            .icon(IconName::ArrowUpRight)
                            .tooltip("See this release on Discogs")
                            .accessibility_label("See this release on Discogs")
                            .on_click(move |_, _, cx| cx.open_url(&url))
                    })),
            );
        // From the side it is on: the next from the right, the last from the left.
        let (came, way) = self.came;
        let t = came.eased(cx);
        let (seen, down) = self.enter(1, cx);
        now.opacity(t * seen)
            .left(px((1. - t) * 36. * way))
            .top(px(down))
    }

    /// Back, how far through the track it is, and forward.
    fn transport(&self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let deck = self.player.read(cx).deck();
        let skip = |id: &'static str, path, label: &'static str, keys, able: bool| {
            let icon = Icon::empty().path(path).size(px(15.));
            Button::new(id)
                .ghost()
                .size(px(30.))
                .rounded(px(15.))
                .child(icon.text_color(if able { p.muted } else { p.strong }))
                .tooltip(format!("{label}  {keys}"))
                .accessibility_label(label)
                .disabled(!able)
        };
        let previous = skip(
            "previous",
            PREVIOUS,
            "Previous track",
            "⌘←",
            deck.has_previous(),
        )
        .on_click(
            cx.listener(|this, _, _, cx| this.player.update(cx, |player, cx| player.previous(cx))),
        );
        let next = skip("next", NEXT, "Next track", "⌘→", deck.has_next()).on_click(
            cx.listener(|this, _, _, cx| this.player.update(cx, |player, cx| player.next(cx))),
        );
        // In line with the waveform, not with what is written under it.
        let beside = |button| div().flex_none().pb(px(UNDER_WAVEFORM)).child(button);
        let (seen, down) = self.enter(2, cx);
        h_flex()
            .relative()
            .top(px(down))
            .opacity(seen)
            .w_full()
            .flex_none()
            .gap_2()
            .px_5()
            .pt_3()
            .pb_4()
            .child(beside(previous))
            .child(self.progress(track, cx))
            .child(beside(next))
    }

    fn progress(&self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let player = self.player.read(cx);
        let length = track.length.seconds();
        let elapsed = player
            .deck()
            .elapsed(Now::get().instant)
            .as_secs_f32()
            .min(length as f32);
        let fraction = |seconds: f32| (seconds / length.max(1) as f32).clamp(0., 1.);
        let counts_at = scrobble_point(track.length).map(|point| fraction(point as f32));
        let (icon, text) = status(player);
        let total = match track.length {
            Length::Discogs(_) => clock(length),
            _ => format!("~{}", clock(length)),
        };
        let spoken = format!("{} of {}", clock(elapsed as u32), clock(length));
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(WAVEFORM))
                    .child(
                        div()
                            .id("progress")
                            .role(Role::ProgressIndicator)
                            .aria_label("Track progress")
                            .aria_value(spoken)
                            .size_full()
                            .child(waveform(
                                &track.title,
                                fraction(elapsed),
                                counts_at,
                                record::BUTTON + 18.,
                                p,
                                Stance {
                                    awake: self.awake.value(cx),
                                    grown: self.grown.eased(cx),
                                },
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(self.play_button(cx)),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(px(UNDER_WAVEFORM))
                    .gap_2()
                    .text_xs()
                    .text_color(p.muted)
                    // Both ends share what is left, which keeps the middle in the middle.
                    .child(div().flex_1().child(clock(elapsed as u32)))
                    .child(
                        h_flex()
                            .id("status")
                            .role(Role::Status)
                            .aria_label(text.clone())
                            .min_w_0()
                            .gap_1()
                            .children(
                                icon.map(|icon| Icon::new(icon).size(px(12.)).text_color(p.accent)),
                            )
                            .child(div().truncate().child(text)),
                    )
                    .child(div().id("length").flex_1().text_right().child(total)),
            )
    }

    /// The record, which plays when it is pressed.
    fn play_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let label = if self.spin.playing { "Pause" } else { "Play" };
        let clear = ButtonCustomVariant::new(cx)
            .hover(gpui_kit::white().opacity(0.1))
            .active(gpui_kit::black().opacity(0.2));
        div()
            .relative()
            .size(px(record::BUTTON))
            .flex_none()
            .child(record::button(self.spin, self.pressed.eased(cx), cx))
            .child(
                Button::new("play")
                    .custom(clear)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(record::BUTTON))
                    .rounded(px(record::BUTTON / 2.))
                    .tooltip(format!("{label}  space"))
                    .accessibility_label(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.player.update(cx, |player, cx| player.toggle(cx))
                    })),
            )
    }

    /// For a record that was played without the app. It asks first: Last.fm has no way for
    /// an app to take a play back.
    fn scrobble_all(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let left = player.left_to_scrobble();
        let marks = || (0..player.deck().tracks().len()).filter_map(|track| player.mark(track));
        if self.asking && left > 0 {
            let tracks = if left == 1 {
                "1 track".into()
            } else {
                format!("{left} tracks")
            };
            return bits::panel(cx)
                .id("scrobble-all-sure")
                .role(Role::Group)
                .aria_label("Scrobble all")
                .p_4()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_sm().font_semibold().child(format!("Scrobble {tracks} now?")))
                        .child(bits::note("They’ll be dated as if the record has just finished. The app can’t take them back afterwards.", cx)),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("scrobble-all-yes")
                                .h(px(36.))
                                .px_5()
                                .rounded(px(18.))
                                .primary()
                                .label(format!("Scrobble {left}"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.asking = false;
                                    this.player.update(cx, |player, cx| player.scrobble_all(Now::get(), cx));
                                })),
                        )
                        .child(
                            Button::new("scrobble-all-no")
                                .h(px(36.))
                                .px_4()
                                .rounded(px(18.))
                                .ghost()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.asking = false;
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element();
        }
        let label = if left > 0 {
            if marks().next().is_none() {
                "Scrobble All"
            } else {
                "Scrobble the Rest"
            }
        } else if marks().any(|mark| *mark == Mark::Waiting) {
            "Waiting to Scrobble"
        } else if marks()
            .next()
            .is_some_and(|_| marks().all(|mark| *mark == Mark::Scrobbled))
        {
            "All Scrobbled"
        } else {
            "Nothing Left to Scrobble"
        };
        Button::new("scrobble-all")
            .h(px(40.))
            .rounded(px(20.))
            .w_full()
            .label(label)
            .disabled(left == 0)
            .on_click(cx.listener(|this, _, _, cx| {
                if this.player.update(cx, |player, cx| player.may_play(cx)) {
                    this.asking = true;
                    // What it asks is taller than the button was.
                    this.tracks.scroll_to_bottom();
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn track_list(&self, album: &Album, window: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        // They are on the scene's sheet, for as long as there is one.
        let on_scene = self.scene.is_shown(cx);
        let (seen, down) = self.enter(if on_scene { 0 } else { 3 }, cx);
        let down = if on_scene {
            self.ride(self.tracks_sheet(window), window, cx)
        } else {
            down
        };
        let mut list = Vec::new();
        for line in lines(&album.tracks) {
            list.push(match line {
                Line::Side(name) => div()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .child(bits::heading(name, cx))
                    .into_any_element(),
                Line::Track(index) => self
                    .track_row(index, &album.tracks[index], album, cx)
                    .into_any_element(),
            });
        }
        list.push(div().pt_4().child(self.scrobble_all(cx)).into_any_element());
        let year = album.year.map(|year| format!("{year}"));
        let about = [Some(album.title.clone()), year]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        list.push(
            div()
                .px_3()
                .pt_4()
                .pb_2()
                .child(bits::note(about, cx))
                .child({
                    let words = "Data provided by Discogs.";
                    let note = bits::note(words, cx);
                    match album.url.clone() {
                        Some(url) => bits::opens(note, "data-by", words, url).into_any_element(),
                        None => note.into_any_element(),
                    }
                })
                .into_any_element(),
        );
        div()
            .relative()
            .top(px(down))
            .opacity(seen)
            .w_full()
            .flex_1()
            .min_h_0()
            // Clear of the sheet's round corners.
            .pt_2()
            .rounded_t(px(28.))
            .when(!on_scene, |sheet| {
                sheet
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(p.panel, 0.),
                        linear_color_stop(p.ground, 1.),
                    ))
                    .shadow(scene::sheet_shadows(p, 0.))
            })
            .child(
                div()
                    .id("tracks")
                    .test_support()
                    .role(Role::List)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.tracks)
                    .px_3()
                    .pb_3()
                    .children(list),
            )
            .vertical_scrollbar(&self.tracks)
    }

    fn track_row(
        &self,
        index: usize,
        track: &Track,
        album: &Album,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = look::palette(cx);
        let player = self.player.read(cx);
        let on = player.deck().at() == index;
        let playing = on && player.deck().is_playing();
        let label = format!("Play {}, {}", track.title, track.length.label());
        let mark = player.mark(index).map(|mark| match mark {
            Mark::Scrobbled => (IconName::Check, p.accent),
            Mark::Waiting => (IconName::Clock, p.muted),
            Mark::Refused => (IconName::TriangleAlert, p.red),
        });
        let position: AnyElement = if playing {
            Icon::new(IconName::AudioLines)
                .size(px(14.))
                .text_color(p.accent)
                .into_any_element()
        } else {
            div()
                .truncate()
                .child(SharedString::from(track.position.clone()))
                .into_any_element()
        };
        // Said only when it isn't who the album is by.
        let artist =
            (track.artist != album.artist).then(|| SharedString::from(track.artist.clone()));
        h_flex()
            .id(("track", index))
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(on)
            .tab_index(0)
            .w_full()
            .min_w_0()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(px(12.))
            .cursor_pointer()
            .text_sm()
            .when(on, |row| row.bg(p.accent.opacity(0.13)).font_medium())
            .hover(|row| {
                row.bg(if on {
                    p.accent.opacity(0.18)
                } else {
                    p.well.opacity(0.8)
                })
            })
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|row| row.border_color(p.accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.player
                    .update(cx, |player, cx| player.play_from(index, cx))
            }))
            .child(
                div()
                    .w(px(30.))
                    .flex_none()
                    .text_xs()
                    .text_color(p.muted)
                    .child(position),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .when(on, |title| title.text_color(p.accent))
                            .child(SharedString::from(track.title.clone())),
                    )
                    .children(artist.map(|artist| {
                        div().text_xs().truncate().text_color(p.muted).child(artist)
                    })),
            )
            .children(mark.map(|(icon, colour)| {
                let t = self
                    .marks
                    .get(index)
                    .map_or(1., |(_, change)| change.along(cx));
                // A little too large on the way.
                let size = 14. * t * (1. + 1.2 * (1. - t));
                div()
                    .size(px(14.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(size)).text_color(colour))
            }))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(p.muted)
                    .child(track.length.label()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_found_past_the_headings() {
        let track = |position: &str| Track {
            position: position.into(),
            title: String::new(),
            artist: String::new(),
            length: Length::Assumed,
        };
        let tracks = ["A1", "A2", "B1", "B2"].map(track);
        // Side A, A1, A2, Side B, B1, B2.
        assert_eq!(
            [0, 1, 2, 3].map(|index| row_of(&tracks, index)),
            [1, 2, 4, 5]
        );
        assert_eq!(row_of(&["1", "2"].map(track), 1), 1);
    }
}
