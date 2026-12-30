//! The block of colour behind the bar and the cover. It ends in grooves: lines round its
//! edge that get thinner and fainter the further they are from it, until they are gone.

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, PathBuilder, Pixels, Window, canvas, div, linear_color_stop, linear_gradient, point, px,
};

use super::look::Palette;
use super::motion::ramp;

/// How round its corners are.
pub const ROUND: f32 = 44.;
/// How far apart the grooves are, and how many.
const GAP: f32 = 8.;
const GROOVES: u8 = 9;

/// All of it, as deep as this.
pub fn draw(p: Palette, deep: f32) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| grooves(p, deep, bounds, window),
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(deep))
                .rounded_b(px(ROUND))
                .bg(linear_gradient(
                    115.,
                    linear_color_stop(p.hood.0, 0.),
                    linear_color_stop(p.hood.1, 1.),
                )),
        )
}

fn grooves(p: Palette, deep: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    // There are none until there is something for them to go round.
    let there = ramp(deep, 0., 2. * ROUND);
    if there == 0. {
        return;
    }
    let width = f32::from(bounds.size.width);
    let round = ROUND.min(deep / 2.);
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
    window.paint_layer(|window| {
        for groove in 0..GROOVES {
            let out = f32::from(groove) / f32::from(GROOVES - 1);
            let thick = 5. * (1. - out).powf(1.3) + 0.7;
            // The first is close to the edge, and as they get thinner more shows between them.
            let away = GAP * f32::from(groove) + 4.6;
            // The corners turn about the same point as the hood's own do, so that the lines
            // stay as far apart all the way round. They leave by the sides of the window.
            let (top, bottom, turn) = (deep - round, deep + away, round + away);
            // How far along each end of a quarter circle its handle is.
            let handle = turn * 0.5523;
            let mut path = PathBuilder::stroke(px(thick));
            path.move_to(at(-away, top));
            path.cubic_bezier_to(
                at(round, bottom),
                at(-away, top + handle),
                at(round - handle, bottom),
            );
            path.line_to(at(width - round, bottom));
            path.cubic_bezier_to(
                at(width + away, top),
                at(width - round + handle, bottom),
                at(width + away, top + handle),
            );
            let Ok(path) = path.build() else { continue };
            let seen = there * (0.78 * (1. - out).powf(1.2) + 0.05);
            window.paint_path(
                path,
                linear_gradient(
                    90.,
                    linear_color_stop(p.hood.0.opacity(seen), 0.),
                    linear_color_stop(p.hood.1.opacity(seen), 1.),
                ),
            );
        }
    });
}
