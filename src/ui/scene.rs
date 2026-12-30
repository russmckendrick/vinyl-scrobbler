//! What is behind the pages where a record is chosen: its grooves, as fine lines round a sun,
//! and the sheet that a page's own things are on. The opening page has the sun coming up from
//! behind the sheet, and while the microphone is listened to the lines ripple with it.
//!
//! The picture never just goes. On the way to another page it shrinks into whatever that page
//! has at the top, which for the player is the sleeve, and it grows out of there on the way
//! back.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Background, Bounds, BoxShadow, Hsla,
    ImageSource, ObjectFit, PathBuilder, Pixels, Rgba, Size, Window, canvas, div, fill, img,
    linear_color_stop, linear_gradient, point, px, size,
};

use super::levels::Levels;
use super::motion::{Change, Glide, ramp};
use super::{BAR, bits, look, record};
use crate::apple;

/// How many lines there are.
const LINES: usize = 32;
/// How far the loudest sound bends one.
const BEND: f32 = 10.;
/// How far the sun is from the first line, when the picture fills the window.
const CLEAR: f32 = 14.;
/// How tall the sheet is while a search is being thought of or made.
pub const ASKING: f32 = 176.;
/// How far down the window the sheet starts with what was found on it.
pub const FOUND: f32 = BAR + 94.;

/// How far under the top of the opening page's sheet its field is.
const FIELD: f32 = 98.;
/// How round the sheet's corners are, and the player's.
const ROUND: (f32, f32) = (34., 28.);

/// Part of the window, in pixels.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// How round its corners are.
    pub round: f32,
}

impl Frame {
    fn towards(self, to: Self, t: f32) -> Self {
        let at = |from: f32, to: f32| from + (to - from) * t;
        Self {
            left: at(self.left, to.left),
            top: at(self.top, to.top),
            width: at(self.width, to.width),
            height: at(self.height, to.height),
            round: at(self.round, to.round),
        }
    }
}

/// What a page without the scene has for the picture to go into.
pub struct Hero {
    pub frame: Frame,
    /// How tall its sheet is, or less than nothing if it hasn't one.
    pub sheet: f32,
    /// The colours of the page.
    pub under: look::Palette,
    /// What takes the picture's place, if it is a sleeve, and how much of it there is.
    pub front: Option<(ImageSource, f32)>,
    /// Whether the picture is still there when it arrives. Otherwise it fades.
    pub stays: bool,
}

/// Where things are, in pixels.
#[derive(Clone, Copy)]
struct Place {
    /// How tall the sheet is.
    sheet: f32,
    /// How far down the window the middle of the sun is.
    sun: f32,
    /// How far from there the first line is, and each one from the last.
    first: f32,
    gap: f32,
    /// How far the sun is from the first line.
    clear: f32,
    /// How thick the lines are, out of 1.
    thick: f32,
}

impl Place {
    /// All of it in a frame.
    fn within(frame: Frame, sheet: f32) -> Self {
        let half = frame.width.min(frame.height) / 2.;
        let first = half * 0.3;
        // Into the corners, where there are any.
        let reach = 1.32 - 0.37 * (frame.round / half).min(1.);
        Self {
            sheet,
            sun: frame.top + frame.height / 2.,
            first,
            gap: (half * reach - first) / (LINES - 1) as f32,
            clear: half * 0.08,
            thick: 0.5,
        }
    }

    /// The sun half way up from behind a sheet as tall as this.
    fn horizon(sheet: f32, window: f32) -> Self {
        Self {
            sheet,
            sun: window - sheet,
            first: 98.,
            gap: 12.5,
            clear: CLEAR,
            thick: 1.,
        }
    }

    /// The whole of it, in the middle of what the sheet leaves.
    fn midday(sheet: f32, window: f32) -> Self {
        Self {
            sheet,
            sun: (BAR + window - sheet) / 2.,
            first: 74.,
            gap: 11.,
            clear: CLEAR,
            thick: 1.,
        }
    }

    fn towards(self, to: Self, t: f32) -> Self {
        let at = |from: f32, to: f32| from + (to - from) * t;
        Self {
            sheet: at(self.sheet, to.sheet),
            sun: at(self.sun, to.sun),
            first: at(self.first, to.first),
            gap: at(self.gap, to.gap),
            clear: at(self.clear, to.clear),
            thick: at(self.thick, to.thick),
        }
    }
}

/// What a page asks of the scene.
#[derive(Clone, Copy)]
pub struct Cue {
    pub shown: bool,
    /// How tall the opening page and the listening one need the sheet to be.
    pub start: f32,
    pub listen: f32,
    pub listening: bool,
    /// Whether there is anything to ripple with, and whether it has been recognised.
    pub ripple: bool,
    pub heard: bool,
    pub finding: bool,
    pub found: bool,
    /// Whether there is a field to type in, on the opening page or up at the top.
    pub field: bool,
}

pub struct Scene {
    shown: Glide,
    start: Glide,
    listen: Glide,
    /// These go from 0 to 1.
    listening: Glide,
    ripple: Glide,
    heard: Glide,
    finding: Glide,
    found: Glide,
    /// How much of the field there is, and how far it is from the sheet to the top.
    field: Glide,
    raised: Glide,
    /// The lines coming out from the sun.
    risen: Change,
    /// Whether sound is being taken in.
    live: bool,
    levels: Rc<RefCell<Levels>>,
}

impl Scene {
    pub fn new() -> Self {
        let at = |over| Glide::at(0., Change::over(over));
        Self {
            shown: at(780),
            start: at(850),
            listen: at(850),
            listening: at(1000),
            ripple: at(1200),
            heard: at(600),
            finding: at(850),
            found: at(850),
            field: at(300),
            raised: at(850),
            risen: Change::over(1300),
            live: false,
            levels: Rc::default(),
        }
    }

    pub fn go(&mut self, cue: Cue, cx: &App) {
        let to = |yes| if yes { 1. } else { 0. };
        // Behind the player it stays as it was.
        self.live = cue.shown && cue.ripple;
        if cue.shown {
            let hidden = !self.is_shown(cx);
            if hidden {
                self.risen.set_off(cx);
            }
            for (glide, to) in [
                (&mut self.start, cue.start),
                (&mut self.listen, cue.listen),
                (&mut self.listening, to(cue.listening)),
                (&mut self.ripple, to(cue.ripple)),
                (&mut self.heard, to(cue.heard)),
                (&mut self.finding, to(cue.finding)),
                (&mut self.found, to(cue.found)),
            ] {
                if hidden {
                    glide.put(to);
                } else {
                    glide.go(to, cx);
                }
            }
        }
        self.shown.go(to(cue.shown), cx);
        // It comes up where it will be, unless it is there already.
        let up = to(cue.finding);
        if self.field.value(cx) == 0. {
            self.raised.put(up);
        } else if cue.field {
            self.raised.go(up, cx);
        }
        self.field.go(to(cue.field), cx);
    }

    /// Whether there is any of it to see.
    pub fn is_shown(&self, cx: &App) -> bool {
        self.shown.value(cx) > 0.
    }

    /// Whether it is all there is to see.
    pub fn is_all(&self, cx: &App) -> bool {
        self.shown.value(cx) == 1.
    }

    /// How tall the sheet is at this moment.
    pub fn sheet(&self, hero: f32, window: f32, cx: &App) -> f32 {
        let place = self.place(window, cx);
        hero + (place.sheet - hero) * self.shown.value(cx)
    }

    /// How far down the window the field is, and how much of it there is to see.
    pub fn field(&self, hero: f32, window: f32, cx: &App) -> Option<(f32, f32)> {
        let seen = self.field.value(cx);
        let low = window - self.sheet(hero, window, cx) + FIELD;
        let high = BAR + 12.;
        (seen > 0.).then(|| (low + (high - low) * self.raised.value(cx), seen))
    }

    /// The window opens with it there, and only the lines still to come.
    pub fn open(&mut self) {
        self.shown.put(self.shown.end());
        self.field.put(self.field.end());
    }

    pub fn is_moving(&self, cx: &App) -> bool {
        self.risen.is_on(cx)
            || [
                self.shown,
                self.start,
                self.listen,
                self.listening,
                self.ripple,
                self.heard,
                self.finding,
                self.found,
                self.field,
                self.raised,
            ]
            .into_iter()
            .any(|glide| glide.is_on(cx))
    }

    fn place(&self, window: f32, cx: &App) -> Place {
        let listen = Place::midday(self.listen.value(cx), window);
        let found = Place {
            sheet: window - FOUND,
            sun: FOUND + 10.,
            first: 60.,
            gap: 11.5,
            clear: CLEAR,
            thick: 1.,
        };
        let here =
            Place::horizon(self.start.value(cx), window).towards(listen, self.listening.value(cx));
        let finding = Place::horizon(ASKING, window).towards(found, self.found.value(cx));
        here.towards(finding, self.finding.value(cx))
    }

    /// Nothing at all while a record is on show.
    pub fn draw(&self, hero: Hero, window: &Window, cx: &App) -> Option<AnyElement> {
        let shown = self.shown.value(cx);
        if shown <= 0. {
            return None;
        }
        let (p, sky) = (look::of(None, cx), look::sky(cx));
        let Size { width, height } = window.viewport_size().map(f32::from);
        // It goes a little way past the window's edges, or they would show round it for as long
        // as it takes to settle.
        let past = |side: f32| side * 0.07;
        let whole = Frame {
            left: -past(width),
            top: -past(height),
            width: width + 2. * past(width),
            height: height + 2. * past(height),
            round: 0.,
        };
        let mut frame = hero.frame.towards(whole, shown);
        // Rounder on the way than at either end.
        frame.round += 70. * shown * (1. - shown);
        let place = Place::within(hero.frame, hero.sheet).towards(self.place(height, cx), shown);
        let still = cx.reduce_motion();
        let lines = Lines {
            middle: (frame.width / 2., place.sun - frame.top),
            first: place.first,
            gap: place.gap,
            clear: place.clear,
            thick: place.thick,
            risen: self.risen.eased(cx),
            bend: if still { 0. } else { self.ripple.value(cx) },
            swell: self.ripple.value(cx),
            sky,
        };
        let drawn = move |levels: Rc<RefCell<Levels>>| {
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| lines.paint(&levels.borrow(), bounds, window),
            )
            .size_full()
        };
        let levels = self.levels.clone();
        let grooves = div().absolute().inset_0();
        let grooves = if self.live {
            let time = Animation::new(Duration::from_secs(1))
                .repeat()
                .with_max_fps(30.);
            grooves
                .with_animation("grooves", time, move |grooves, _| {
                    levels.borrow_mut().hear(apple::loudness());
                    grooves.child(drawn(levels.clone()))
                })
                .into_any_element()
        } else {
            grooves.child(drawn(levels)).into_any_element()
        };
        // What the sun has on it while it is all there to see.
        let up = self.listening.value(cx) * (1. - self.finding.value(cx)) * shown;
        let heard = self.heard.value(cx);
        let sign = |icon, seen: f32| {
            const SIDE: f32 = 30.;
            div()
                .absolute()
                .left(px((frame.width - SIDE) / 2.))
                .top(px(place.sun - frame.top - SIDE / 2.))
                .opacity(seen * up)
                .child(Icon::new(icon).size(px(SIDE)).text_color(sky.on_sun))
        };
        // The sleeve comes through on the way.
        let front = hero.front.map(|(picture, dressed)| {
            div()
                .absolute()
                .inset_0()
                .opacity(ramp(shown, 0.6, 0.12) * dressed)
                .child(
                    img(picture)
                        .size_full()
                        .rounded(px(frame.round))
                        .object_fit(ObjectFit::Cover),
                )
        });
        let seen = if hero.stays {
            1.
        } else {
            ramp(shown, 0.02, 0.3)
        };
        let picture = div()
            .absolute()
            .left(px(frame.left))
            .top(px(frame.top))
            .w(px(frame.width))
            .h(px(frame.height))
            .rounded(px(frame.round))
            .opacity(seen)
            .shadow(record::shadows(p, 1. - shown))
            .child(
                div()
                    .size_full()
                    .relative()
                    .overflow_hidden()
                    .rounded(px(frame.round))
                    .bg(backdrop(sky))
                    .child(grooves)
                    .when(up > 0., |picture| {
                        picture
                            .child(sign(IconName::Mic, 1. - heard))
                            .child(sign(IconName::Music, heard))
                    })
                    // The lines go out before they come to what is written on the bar.
                    .child(
                        div()
                            .absolute()
                            .top(px((-frame.top).max(0.)))
                            .left_0()
                            .w_full()
                            .h(px(BAR + 30.))
                            .rounded_t(px(frame.round))
                            .opacity(ramp(shown, 0.5, 1.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(sky.top, 0.48),
                                linear_color_stop(sky.top.opacity(0.), 1.),
                            )),
                    )
                    .children(front),
            );
        let sheet = div()
            .absolute()
            .left_0()
            .w_full()
            .top(px(height - place.sheet))
            .h(px(place.sheet.max(0.)))
            .rounded_t(px(ROUND.1 + (ROUND.0 - ROUND.1) * shown))
            .bg(linear_gradient(
                180.,
                linear_color_stop(mix(hero.under.panel, p.panel, shown), 0.),
                linear_color_stop(mix(hero.under.ground, p.panel, shown), 1.),
            ))
            .shadow(sheet_shadows(hero.under, shown));
        Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .child(picture)
                .when(place.sheet > 0., |scene| scene.child(sheet))
                .into_any_element(),
        )
    }
}

/// What is round the sheet with the tracks on it, and less of it the more this is the scene's.
pub fn sheet_shadows(p: look::Palette, shown: f32) -> Vec<BoxShadow> {
    let edge = p
        .accent
        .opacity(if p.night { 0.3 } else { 0.16 } * (1. - shown));
    let deep = if p.night { 0.28 - 0.06 * shown } else { 0.06 };
    vec![
        BoxShadow::new(px(0.), px(-1.), edge).blur_radius(px(1.)),
        bits::shadow(deep, -8. + 4. * shown, 24. - 6. * shown),
    ]
}

fn backdrop(sky: look::Sky) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(sky.top, 0.),
        linear_color_stop(sky.bottom, 1.),
    )
}

/// The picture as it is once it has shrunk into a sleeve, for a record without one.
pub fn sleeve(side: f32, cx: &App) -> impl IntoElement {
    let sky = look::sky(cx);
    let frame = Frame {
        width: side,
        height: side,
        round: record::CORNER,
        ..Frame::default()
    };
    let place = Place::within(frame, 0.);
    let lines = Lines {
        middle: (side / 2., place.sun),
        first: place.first,
        gap: place.gap,
        clear: place.clear,
        thick: place.thick,
        risen: 1.,
        bend: 0.,
        swell: 0.,
        sky,
    };
    div()
        .size_full()
        .overflow_hidden()
        .rounded(px(record::CORNER))
        .bg(backdrop(sky))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| lines.paint(&Levels::default(), bounds, window),
            )
            .size_full(),
        )
}

/// The lines and the sun, ready to be painted.
#[derive(Clone, Copy)]
struct Lines {
    middle: (f32, f32),
    first: f32,
    gap: f32,
    clear: f32,
    thick: f32,
    /// These go from 0 to 1.
    risen: f32,
    bend: f32,
    swell: f32,
    sky: look::Sky,
}

impl Lines {
    fn paint(self, levels: &Levels, bounds: Bounds<Pixels>, window: &mut Window) {
        let middle = bounds.origin + point(px(self.middle.0), px(self.middle.1));
        let round =
            |radius: f32| Bounds::centered_at(middle, size(px(radius * 2.), px(radius * 2.)));
        // In one layer, for the GPU to have them all at once.
        window.paint_layer(|window| {
            for line in 0..LINES {
                let out = line as f32 / (LINES - 1) as f32;
                // The nearest to the sun comes first.
                let come = (self.risen * 1.7 - out * 0.7).clamp(0., 1.);
                if come <= 0. {
                    break;
                }
                let radius = self.first + line as f32 * self.gap - (1. - come) * 18. * self.thick;
                let colour =
                    mix(self.sky.near, self.sky.far, out).opacity((1. - 0.72 * out) * come);
                let thick = (2.1 - 1.1 * out) * self.thick;
                // The first few are held back, to stay off the sun.
                let held = 0.45 + 0.55 * (line as f32 / 4.).min(1.);
                let bend = BEND * self.bend * levels.at(line) * held * (1. - 0.45 * out);
                let wave = levels.moment() * 0.035 + line as f32 * 0.33;
                let at = |turn: f32| {
                    let radius = radius + bend * wobble(turn, wave);
                    middle + point(px(radius * turn.cos()), px(radius * turn.sin()))
                };
                // A box with a round border would do for the straight ones, but only in whole
                // pixels, and the lines get thinner by less than that.
                if let Ok(path) = ring(at, px(thick)) {
                    window.paint_path(path, colour);
                }
            }
        });
        let swell = 1. + 0.07 * self.swell * levels.at(0);
        let sun = (self.first - self.clear) * swell * (0.8 + 0.2 * self.risen);
        window.paint_quad(
            fill(
                round(sun),
                linear_gradient(
                    180.,
                    linear_color_stop(self.sky.sun.0, 0.),
                    linear_color_stop(self.sky.sun.1, 1.),
                ),
            )
            .corner_radii(px(sun)),
        );
    }
}

/// How far a line is bent at this angle, from -1 to 1. It joins up with itself.
fn wobble(turn: f32, wave: f32) -> f32 {
    0.6 * (turn * 5. + wave).sin() + 0.4 * (turn * 8. - wave * 1.7).sin()
}

/// A closed line through what `at` says for each angle.
fn ring(
    at: impl Fn(f32) -> gpui_kit::Point<Pixels>,
    thick: Pixels,
) -> Result<gpui_kit::Path, impl std::fmt::Debug> {
    const POINTS: usize = 96;
    let points: Vec<_> = (0..POINTS)
        .map(|point| at(point as f32 / POINTS as f32 * TAU))
        .collect();
    // Curves from half way to each point to half way to the next have no corners.
    let half = |a: usize| {
        let (a, b) = (points[a % POINTS], points[(a + 1) % POINTS]);
        point((a.x + b.x) / 2., (a.y + b.y) / 2.)
    };
    let mut path = PathBuilder::stroke(thick);
    path.move_to(half(0));
    for next in 1..=POINTS {
        path.curve_to(half(next), points[next % POINTS]);
    }
    path.close();
    path.build()
}

fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (from, to): (Rgba, Rgba) = (from.into(), to.into());
    let at = |from: f32, to: f32| from + (to - from) * t;
    Rgba {
        r: at(from.r, to.r),
        g: at(from.g, to.g),
        b: at(from.b, to.b),
        a: 1.,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bent_line_joins_up_and_goes_no_further_than_it_should() {
        for wave in [0., 1., 40.] {
            assert!((wobble(0., wave) - wobble(TAU, wave)).abs() < 0.001);
            for step in 0..360 {
                assert!(wobble(step as f32 / 360. * TAU, wave).abs() <= 1.);
            }
        }
    }

    #[test]
    fn the_sun_is_clear_of_the_bar_in_the_smallest_window() {
        let window = crate::shell::SMALLEST.1;
        for place in [
            Place::horizon(ASKING, window),
            Place::midday(super::super::listen::TALLEST, window),
        ] {
            assert!(
                place.sun - (place.first - CLEAR) * 1.07 > BAR,
                "{}",
                place.sun
            );
        }
    }
}
