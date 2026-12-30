//! Colours, which all come from the sleeve. Its strongest is the hood at the top of the
//! window and, made light or dark enough to read, the accent. Everything under the hood is a
//! shade of its next strongest. This is the one place colours are written down.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Global, Hsla, Rgba, WindowAppearance, hsla, px, rgb, rgba};

use crate::artwork::Colours;
use crate::settings;

/// WCAG AA for text, which is what the accent has to manage against what is behind it.
const LEGIBLE: f32 = 4.5;

#[derive(Clone, Copy)]
pub struct Palette {
    pub night: bool,
    /// The block of colour at the top, from left to right.
    pub hood: (Hsla, Hsla),
    /// What is written on the hood.
    pub on_hood: Hsla,
    /// The buttons that matter most, and what is written on them.
    pub button: Hsla,
    pub on_button: Hsla,
    /// The ground where it comes out from under the hood.
    pub crest: Hsla,
    pub ground: Hsla,
    pub panel: Hsla,
    pub well: Hsla,
    pub deep: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub hairline: Hsla,
    pub strong: Hsla,
    pub accent: Hsla,
    /// The part of the track that has been played.
    pub played: Hsla,
    /// What is written on the accent.
    pub on_accent: Hsla,
    pub red: Hsla,
    pub green: Hsla,
}

/// What the grooves are drawn with, where a record is chosen. Always the app's own.
#[derive(Clone, Copy)]
pub struct Sky {
    pub top: Hsla,
    pub bottom: Hsla,
    /// From its top to its bottom.
    pub sun: (Hsla, Hsla),
    pub on_sun: Hsla,
    /// The line nearest the sun, and the one furthest from it.
    pub near: Hsla,
    pub far: Hsla,
}

pub fn sky(cx: &App) -> Sky {
    let night = palette(cx).night;
    let fixed = |day: u32, dark: u32| -> Hsla { rgb(if night { dark } else { day }).into() };
    Sky {
        top: fixed(0xfff6ee, 0x1b1533),
        bottom: fixed(0xfde4d3, 0x231a3a),
        sun: (fixed(0xffc64f, 0xffc64f), fixed(0xf2664f, 0xf2664f)),
        on_sun: fixed(0x3a1220, 0x3a1220),
        near: fixed(0xea5048, 0xff9664),
        far: fixed(0x3c4696, 0x786edc),
    }
}

impl Palette {
    /// The app's own, from its icon, for when there is no sleeve to take a colour from.
    fn own(night: bool) -> Self {
        let fixed = |day: u32, dark: u32| -> Hsla { rgb(if night { dark } else { day }).into() };
        let (ink, accent) = (fixed(0x1d1a2c, 0xf7f1ec), fixed(0xb5322e, 0xff8a5c));
        Self {
            night,
            // From the bottom of the sun to the top of it.
            hood: (fixed(0xf2705a, 0xf2705a), fixed(0xfdb35c, 0xfdb35c)),
            on_hood: fixed(0x2a0f1e, 0x2a0f1e),
            button: fixed(0xd2403a, 0xff8a5c),
            on_button: fixed(0xffffff, 0x1d1026),
            crest: fixed(0xfbe9dd, 0x211b38),
            ground: fixed(0xfbf3ec, 0x171228),
            panel: fixed(0xfffdfb, 0x241f3a),
            well: fixed(0xf5ebe4, 0x302a4b),
            deep: fixed(0xeaddd3, 0x433b62),
            ink,
            muted: fixed(0x655c68, 0xb0a6b4),
            hairline: fixed(0xecdfd6, 0x40395c),
            strong: fixed(0xc4b3aa, 0x6a6187),
            accent,
            played: if night { ink } else { accent },
            on_accent: fixed(0xffffff, 0x1d1026),
            red: fixed(0xb42318, 0xff8a7a),
            green: fixed(0x256033, 0x8fcf9b),
        }
    }

    fn new(night: bool, sleeve: Option<Colours>) -> Self {
        let Some(sleeve) = sleeve else {
            return Self::own(night);
        };
        let main = (sleeve.main.h, (sleeve.main.s * 1.2).clamp(0.7, 0.92));
        let (hue, vivid) = match sleeve {
            Colours {
                other: Some(other), ..
            } => (other.h, (other.s * 0.7).clamp(0.36, 0.5)),
            Colours { main, .. } => (in_shadow(main.h), (main.s * 0.6).clamp(0.24, 0.42)),
        };
        // A lightness for each time of day, and how much of the colour is in it.
        let shade = |much: f32, day: f32, dark: f32| {
            hsla(
                hue,
                (vivid * much).min(1.),
                if night { dark } else { day },
                1.,
            )
        };
        let fixed = |day: u32, dark: u32| -> Hsla { rgb(if night { dark } else { day }).into() };
        let well = shade(0.8, 0.915, 0.17);
        // The well is the hardest to be seen against, except by day at the crest.
        let accent = legible(main, if night { well } else { shade(1., 0.895, 0.) }, night);
        let ink = shade(0.6, 0.11, 0.96);
        let (hood, on_hood) = hood(main, hue);
        Self {
            night,
            hood,
            on_hood,
            button: hood.1,
            on_button: on_hood,
            crest: shade(1.1, 0.895, 0.155),
            ground: shade(1., 0.955, 0.075),
            panel: shade(0.9, 0.99, 0.115),
            well,
            deep: shade(0.8, 0.86, 0.24),
            ink,
            muted: shade(0.45, 0.35, 0.72),
            hairline: shade(0.7, 0.875, 0.185),
            strong: shade(0.6, 0.72, 0.36),
            accent,
            played: if night { ink } else { accent },
            on_accent: if night {
                shade(0.8, 0., 0.07)
            } else {
                rgb(0xffffff).into()
            },
            red: fixed(0xb42318, 0xff8a7a),
            green: fixed(0x256033, 0x8fcf9b),
        }
    }
}

/// A hue as it is in the shade, which is nearer to blue. Yellow would only go muddy.
fn in_shadow(hue: f32) -> f32 {
    const COLDEST: f32 = 0.7;
    // The shorter way round.
    let way = (COLDEST - hue + 0.5).rem_euclid(1.) - 0.5;
    (hue + way * 0.45).rem_euclid(1.)
}

/// The hood's two ends, and what can be read on both: white if the colour will take it
/// without turning to mud, and otherwise a very dark shade of what is under the hood.
fn hood((hue, vivid): (f32, f32), under: f32) -> ((Hsla, Hsla), Hsla) {
    let ends = |light: f32| {
        let from = hsla((hue + 0.985).fract(), vivid, light - 0.04, 1.);
        (from, hsla((hue + 0.015).fract(), vivid, light, 1.))
    };
    let read = |ink: Hsla, (from, to): (Hsla, Hsla)| contrast(ink, from).min(contrast(ink, to));
    let white: Hsla = rgb(0xffffff).into();
    let mut light = 0.56;
    while light >= 0.45 {
        if read(white, ends(light)) >= LEGIBLE {
            return (ends(light), white);
        }
        light -= 0.01;
    }
    let dark = hsla(under, 0.4, 0.07, 1.);
    let mut light = 0.56;
    while read(dark, ends(light)) < LEGIBLE && light < 0.9 {
        light += 0.01;
    }
    (ends(light), dark)
}

/// The sleeve's colour at the first lightness that can be read against `behind`.
fn legible((hue, vivid): (f32, f32), behind: Hsla, night: bool) -> Hsla {
    let step = if night { 0.01 } else { -0.01 };
    let mut colour = hsla(hue, vivid, if night { 0.6 } else { 0.5 }, 1.);
    while contrast(colour, behind) < LEGIBLE && (0.04..0.96).contains(&colour.l) {
        colour.l += step;
    }
    colour
}

/// As WCAG has it: 1 for the same colour, 21 for black on white.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    fn luminance(colour: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = colour.into();
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

struct Look {
    palette: Palette,
    /// The colours of the sleeve on show.
    sleeve: Option<Colours>,
}

impl Global for Look {}

pub fn palette(cx: &App) -> Palette {
    cx.global::<Look>().palette
}

/// Colours a window that is about to open. The system may have changed since the last one.
pub fn start(sleeve: Option<Colours>, cx: &mut App) {
    cx.global_mut::<Look>().sleeve = sleeve;
    apply(cx);
}

/// Takes the colours of this sleeve, or the app's own without one.
pub fn follow(sleeve: Option<Colours>, cx: &mut App) {
    if cx.global::<Look>().sleeve != sleeve {
        cx.global_mut::<Look>().sleeve = sleeve;
        apply(cx);
    }
}

/// The palette there would be with this sleeve on show.
pub fn of(sleeve: Option<Colours>, cx: &App) -> Palette {
    Palette::new(palette(cx).night, sleeve)
}

/// Colours everything to suit the settings, the system and the sleeve, and draws it again.
pub fn apply(cx: &mut App) {
    let night = match settings::get(cx).theme {
        settings::Theme::Dark => true,
        settings::Theme::Light => false,
        settings::Theme::System => matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    let sleeve = cx.try_global::<Look>().and_then(|look| look.sleeve);
    let p = Palette::new(night, sleeve);
    cx.set_global(Look { palette: p, sleeve });

    // Changing mode loads the Kit's own colours, so it comes first.
    Theme::change(
        if night {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    Theme::update(cx, |theme| {
        // `text_sm` comes out at 13px, the Mac's own size.
        theme.font_size = px(15.);
        theme.radius = px(8.);
        theme.radius_lg = px(12.);
        let clear = p.ground.opacity(0.);
        let c = &mut theme.colors;
        (c.background, c.foreground) = (p.ground, p.ink);
        (c.popover, c.popover_foreground) = (p.panel, p.ink);
        (c.group_box, c.group_box_foreground) = (p.panel, p.ink);
        (c.muted, c.muted_foreground) = (p.well, p.muted);
        (c.border, c.input, c.window_border) = (p.hairline, p.strong, p.hairline);
        (c.caret, c.ring) = (p.accent, p.accent);
        (c.link, c.link_hover, c.link_active) = (p.accent, p.accent, p.accent);
        c.selection = p.accent.opacity(0.3);
        (c.title_bar, c.title_bar_border) = (clear, clear);
        let (pressed, held) = (p.accent.opacity(0.88), p.accent.opacity(0.76));
        (
            c.primary,
            c.primary_foreground,
            c.primary_hover,
            c.primary_active,
        ) = (p.accent, p.on_accent, pressed, held);
        (c.button_primary, c.button_primary_foreground) = (p.button, p.on_button);
        (c.button_primary_hover, c.button_primary_active) =
            (p.button.opacity(0.88), p.button.opacity(0.76));
        (
            c.secondary,
            c.secondary_foreground,
            c.secondary_hover,
            c.secondary_active,
        ) = (p.well, p.ink, p.deep, p.deep);
        (
            c.button,
            c.button_foreground,
            c.button_hover,
            c.button_active,
        ) = (p.well, p.ink, p.deep, p.deep);
        (c.button_secondary, c.button_secondary_foreground) = (p.well, p.ink);
        (c.button_secondary_hover, c.button_secondary_active) = (p.deep, p.deep);
        (c.danger, c.danger_foreground) = (p.red, p.ground);
        (c.success, c.success_foreground) = (p.green, p.ground);
        (c.accent, c.accent_foreground) = (p.well, p.ink);
        (c.tab, c.tab_bar, c.tab_foreground) = (clear, clear, p.muted);
        (c.tab_active, c.tab_active_foreground, c.tab_bar_segmented) = (p.panel, p.ink, p.well);
        (c.switch, c.switch_thumb) = (p.strong, rgb(0xffffff).into());
        (c.progress_bar, c.skeleton, c.overlay) = (p.accent, p.well, rgba(0x00000066).into());
        c.scrollbar = clear;
        (c.scrollbar_thumb, c.scrollbar_thumb_hover) = (p.strong.opacity(0.8), p.muted);
    });
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_that_is_written_with_can_be_read() {
        let hue = |turn: u32, vivid| hsla(turn as f32 / 24., vivid, 0.5, 1.);
        let mut sleeves = vec![None];
        for main in 0..24 {
            for vivid in [0.1, 0.9] {
                let main = hue(main, vivid);
                sleeves.push(Some(Colours { main, other: None }));
                sleeves.extend((0..24).map(|other| {
                    Some(Colours {
                        main,
                        other: Some(hue(other, vivid)),
                    })
                }));
            }
        }
        for (night, sleeve) in sleeves
            .into_iter()
            .flat_map(|sleeve| [(false, sleeve), (true, sleeve)])
        {
            let p = Palette::new(night, sleeve);
            let mut written = vec![
                ("on the accent", p.on_accent, p.accent),
                ("on the hood", p.on_hood, p.hood.0),
                ("on the hood's other end", p.on_hood, p.hood.1),
                ("on a button", p.on_button, p.button),
            ];
            for behind in [p.crest, p.ground, p.panel, p.well] {
                written.extend([
                    ("ink", p.ink, behind),
                    ("muted", p.muted, behind),
                    ("accent", p.accent, behind),
                    ("red", p.red, behind),
                    ("green", p.green, behind),
                ]);
            }
            for (name, ink, behind) in written {
                let ratio = contrast(ink, behind);
                assert!(
                    ratio >= LEGIBLE - 0.05,
                    "{name} at night: {night}, {sleeve:?}: {ratio}"
                );
            }
        }
    }

    #[test]
    fn contrast_runs_from_one_to_twenty_one() {
        let (black, white) = (hsla(0., 0., 0., 1.), hsla(0., 0., 1., 1.));
        assert!((contrast(black, white) - 21.).abs() < 0.01);
        assert!((contrast(white, white) - 1.).abs() < 0.01);
    }
}
