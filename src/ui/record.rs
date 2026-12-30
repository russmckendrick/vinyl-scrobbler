//! The cover, and the record. The record is the play button: it gets up to speed when it is
//! pressed, turns at 33⅓ for as long as it plays, and slows to a stop.

use std::time::{Duration, Instant};

use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Background, BoxShadow, ObjectFit, Role, SharedString, Svg, TimedTransformation,
    Transformation, div, hsla, img, linear_color_stop, linear_gradient, px, radians, rgb, svg,
};

use super::look::{self, Palette};
use super::scene;
use crate::artwork::Sleeve;
use crate::assets::{BUTTON_GROOVES, BUTTON_LABEL, PAUSE, PLAY, SHEEN};

/// The cover's sides in a window of the usual height.
const COVER: f32 = 252.;
/// How large the record is as a button.
pub const BUTTON: f32 = 54.;
/// One turn at 33⅓ a minute.
pub const TURN: Duration = Duration::from_millis(1800);
/// How long the record takes to get up to speed, and to stop.
const UP: Duration = Duration::from_millis(900);
const DOWN: Duration = Duration::from_millis(1300);

/// How large the cover is in a window this tall. A short one still has to have room for the
/// tracks.
pub fn cover_in(window: f32) -> f32 {
    (COVER + (window - 800.) * 0.5).clamp(176., 290.)
}

fn white(alpha: f32) -> gpui_kit::Hsla {
    hsla(0., 0., 1., alpha)
}

fn shadow(alpha: f32, down: f32, spread: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(down), hsla(0., 0., 0., alpha)).blur_radius(px(spread))
}

fn layer(path: &'static str, colour: gpui_kit::Hsla) -> Svg {
    svg()
        .path(path)
        .absolute()
        .inset_0()
        .size_full()
        .text_color(colour)
}

pub fn hood(p: Palette) -> Background {
    linear_gradient(
        150.,
        linear_color_stop(p.hood.1, 0.),
        linear_color_stop(p.hood.0, 1.),
    )
}

/// Which way the record is facing, in turns. GPUI turns it at a steady speed by itself, and
/// this picks it up from there to slow it down, and hands it back once it is up to speed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spin {
    pub playing: bool,
    /// When it was last started or stopped.
    changed: Option<Instant>,
    /// Where it was then.
    from: f32,
    /// How far ahead it is of a record that GPUI started turning when the app opened.
    ahead: f32,
}

/// How many turns a record at full speed makes in this time.
pub fn turns(time: Duration) -> f32 {
    time.as_secs_f32() / TURN.as_secs_f32()
}

impl Spin {
    pub fn new(playing: bool) -> Self {
        Self {
            playing,
            ..Self::default()
        }
    }

    /// Where it is this far into the last change, from 0 to 1, while it is still going on
    /// or if it was to stop. `None` once it is turning steadily.
    fn changing(self, t: f32) -> Option<f32> {
        if self.playing {
            // From a standstill, always faster.
            (t < 1.).then(|| self.from + turns(UP) * t * t / 2.)
        } else {
            Some(self.from + turns(DOWN) * (t - t * t / 2.))
        }
    }

    /// How far through the last change it is.
    fn along(self, now: Instant) -> f32 {
        let over = if self.playing { UP } else { DOWN };
        self.changed.map_or(1., |changed| {
            (now.saturating_duration_since(changed).as_secs_f32() / over.as_secs_f32()).min(1.)
        })
    }

    pub fn is_changing(self, cx: &App) -> bool {
        !cx.reduce_motion() && self.along(cx.background_executor().now()) < 1.
    }

    /// Starts or stops it. `steady` is where GPUI has the record it started with the app.
    pub fn set(&mut self, playing: bool, now: Instant, steady: f32) {
        let t = self.along(now);
        let at = self
            .changing(t)
            .unwrap_or(self.ahead + steady)
            .rem_euclid(1.);
        *self = Self {
            playing,
            changed: Some(now),
            from: at,
            // Where it will be when it is up to speed, less where the other will be by then.
            ahead: at - turns(UP) / 2. - steady,
        };
    }

    /// Turns a layer of the record to face the right way, `t` into the last change.
    fn turned(self, layer: Svg, t: f32) -> Svg {
        let facing = |turns: f32| {
            Transformation::rotate(radians(turns.rem_euclid(1.) * std::f32::consts::TAU))
        };
        match self.changing(t) {
            Some(at) => layer.with_transformation(facing(at)),
            None => layer.with_timed_transformation(
                TimedTransformation::rotation(TURN, facing(self.ahead)).with_max_fps(30.),
            ),
        }
    }
}

/// The record as a button, for a clear one to go on top of. `shown` is how far its icon has
/// come since it last changed.
pub fn button(spin: Spin, shown: f32, cx: &App) -> impl IntoElement {
    const INNER: f32 = BUTTON * 0.5;
    let p = look::palette(cx);
    let t = if cx.reduce_motion() {
        1.
    } else {
        spin.along(cx.background_executor().now())
    };
    let icon = Icon::empty()
        .path(if spin.playing { PAUSE } else { PLAY })
        .size(px(12. * (0.4 + 0.6 * shown)))
        .text_color(p.on_hood.opacity(shown));
    div()
        .absolute()
        .inset_0()
        .rounded_full()
        .bg(rgb(0x121113))
        .border_1()
        .border_color(white(0.14))
        .shadow(vec![
            shadow(if p.night { 0.45 } else { 0.28 }, 3., 10.),
            BoxShadow::new(px(0.), px(0.), p.hood.0.opacity(0.35)).blur_radius(px(14.)),
        ])
        .child(spin.turned(layer(BUTTON_GROOVES, white(0.24)), t))
        // The light stays where it is as the record goes round.
        .child(layer(SHEEN, white(0.26)))
        .child(
            div()
                .absolute()
                .top(px((BUTTON - INNER) / 2. - 1.))
                .left(px((BUTTON - INNER) / 2. - 1.))
                .size(px(INNER))
                .rounded_full()
                .bg(hood(p)),
        )
        .child(spin.turned(layer(BUTTON_LABEL, p.on_hood.opacity(0.5)), t))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                // A triangle looks off centre when it is in the centre.
                .child(icon.when(!spin.playing, |icon| icon.ml(px(1.5)))),
        )
}

/// The same record, going round while something is looked for.
pub fn looking(cx: &App) -> impl IntoElement {
    let spin = Spin {
        playing: true,
        ..Spin::default()
    };
    button(spin, 0., cx)
}

/// How round a sleeve's corners are.
pub const CORNER: f32 = 12.;

/// How large the cover is, out of the room there is for it: a little smaller until the record
/// plays, by how `near` it is.
pub fn side(room: f32, near: f32) -> f32 {
    room * (0.92 + 0.08 * near)
}

pub fn shadows(p: Palette, much: f32) -> Vec<BoxShadow> {
    vec![
        shadow(if p.night { 0.5 } else { 0.3 } * much, 16., 38.),
        shadow(0.18 * much, 2., 6.),
    ]
}

/// The front of a sleeve, or the app's grooves when there is no artwork for it.
fn front(sleeve: Option<&Sleeve>, blur: bool, side: f32, cx: &App) -> gpui_kit::Div {
    let (p, round) = (look::palette(cx), px(CORNER));
    div()
        .size(px(side))
        .rounded(round)
        .overflow_hidden()
        .shadow(shadows(p, 1.))
        .map(|front| match sleeve {
            Some(sleeve) => {
                let picture = if blur { &sleeve.blurred } else { &sleeve.sharp };
                front.child(
                    img(picture.clone())
                        .size_full()
                        .rounded(round)
                        .object_fit(ObjectFit::Cover),
                )
            }
            None => front.child(scene::sleeve(side, cx)),
        })
}

/// The cover, and what it is on its way from.
pub struct Cover<'a> {
    pub sleeve: Option<&'a Sleeve>,
    pub was: Option<&'a Sleeve>,
    /// How far it has come since the last one, from 0 to 1.
    pub dressed: f32,
    /// How near it is: 1 while the record plays, and 0 when it doesn't.
    pub near: f32,
    pub title: SharedString,
    pub blur: bool,
    pub side: f32,
}

/// The cover. It comes forward while its record plays, and a new one is laid over the last.
pub fn cover(cover: Cover, cx: &App) -> impl IntoElement {
    let side = side(cover.side, cover.near);
    let placed = |sleeve| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(front(sleeve, cover.blur, side, cx))
    };
    div()
        .id("artwork")
        .role(Role::Image)
        .aria_label(cover.title.clone())
        .relative()
        .flex_none()
        .size(px(cover.side))
        .when(cover.dressed < 1., |whole| whole.child(placed(cover.was)))
        .child(placed(cover.sleeve).opacity(cover.dressed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shorter way round between two directions.
    fn apart(a: f32, b: f32) -> f32 {
        ((a - b + 0.5).rem_euclid(1.) - 0.5).abs()
    }

    #[test]
    fn the_record_never_jumps_as_it_starts_and_stops() {
        let start = Instant::now();
        let steady = |after: Duration| (0.3 + turns(after)).rem_euclid(1.);
        let after = Duration::from_millis;
        let mut spin = Spin::new(false);

        spin.set(true, start + after(5000), steady(after(5000)));
        // It hands over exactly where a steady record would be.
        let up = spin.from + turns(UP) / 2.;
        assert!(
            apart(up, spin.ahead + steady(after(5000) + UP)) < 0.001,
            "{spin:?}"
        );
        assert_eq!(spin.changing(1.), None);

        // Stopped at speed, and then started again before it had come to rest.
        let was = spin.ahead + steady(after(9000));
        spin.set(false, start + after(9000), steady(after(9000)));
        assert!(apart(spin.from, was) < 0.001, "{spin:?}");
        let halfway = spin.changing(0.5).expect("still slowing down");
        spin.set(
            true,
            start + after(9000) + DOWN / 2,
            steady(after(9000) + DOWN / 2),
        );
        assert!(apart(spin.from, halfway) < 0.001, "{spin:?}");
    }

    #[test]
    fn it_only_ever_turns_forwards() {
        for playing in [true, false] {
            let mut spin = Spin::new(!playing);
            spin.set(playing, Instant::now(), 0.4);
            let facing: Vec<_> = (0..100)
                .filter_map(|t| spin.changing(t as f32 / 100.))
                .collect();
            assert!(facing.windows(2).all(|pair| pair[0] <= pair[1]));
        }
    }
}
