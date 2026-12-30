//! How far through the track the needle is, drawn as a waveform. The shape is made up from
//! the track's name, so a track always looks like itself.

use gpui_kit::{
    Bounds, BoxShadow, Corners, IntoElement, Styled as _, canvas, fill, point, px, size,
};

use super::look::Palette;

const BAR: f32 = 3.;
const GAP: f32 = 3.;

/// The heights of a track's bars, each between 0 and 1.
fn shape(name: &str, bars: usize) -> Vec<f32> {
    // FNV-1a, then xorshift: a stream of numbers that depends only on the name.
    let mut state = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    }) | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    // Verses and choruses: loudness that drifts slowly, under detail that does not.
    let (slow, quick, start) = (0.05 + next() * 0.06, 0.21 + next() * 0.14, next() * 6.);
    (0..bars)
        .map(|bar| {
            let x = bar as f32;
            let loud = 0.62 + 0.2 * (x * slow + start).sin() + 0.13 * (x * quick + start).sin();
            // In from silence and out to it.
            let edge = (x + 1.).min(bars as f32 - x) / 5.;
            (loud * (0.3 + 0.8 * next()) * edge.min(1.)).clamp(0.08, 1.)
        })
        .collect()
}

/// Where each bar is, with half of them on either side of a `space` in the middle.
fn places(width: f32, space: f32) -> Vec<f32> {
    let half = ((width - space) / 2.).max(BAR);
    let bars = ((half + GAP) / (BAR + GAP)).floor() as usize;
    // Up against the space, so that both sides are the same distance from it.
    let spare = half - (bars as f32 * (BAR + GAP) - GAP);
    let left = (0..bars).map(|bar| spare + bar as f32 * (BAR + GAP));
    let right = (0..bars).map(|bar| width - half + bar as f32 * (BAR + GAP));
    left.chain(right).collect()
}

/// How far along a fraction of the track is. Halfway is the middle of the space.
fn along(fraction: f32, width: f32, space: f32) -> f32 {
    let at = fraction * (width - space);
    if (fraction - 0.5).abs() < 0.01 {
        width / 2.
    } else if fraction < 0.5 {
        at
    } else {
        at + space
    }
}

/// How the waveform is standing, both from 0 to 1.
#[derive(Clone, Copy)]
pub struct Stance {
    /// Up while the record plays, and half asleep when it doesn't.
    pub awake: f32,
    /// How far it has grown, from the left, since the track came on.
    pub grown: f32,
}

impl Stance {
    /// What is left of the height of the bar at this fraction of the way along.
    fn height(self, along: f32) -> f32 {
        let grown = (self.grown * 1.7 - along * 0.7).clamp(0., 1.);
        (0.45 + 0.55 * self.awake) * grown
    }
}

/// `played` and `counts_at` are fractions of the track. The waveform parts in the middle to
/// leave a `space`.
pub fn waveform(
    name: &str,
    played: f32,
    counts_at: Option<f32>,
    space: f32,
    p: Palette,
    stance: Stance,
) -> impl IntoElement {
    let name = name.to_owned();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let width = f32::from(bounds.size.width);
            let places = places(width, space);
            let bars = places.len();
            let (left, middle, full) = (
                bounds.origin.x,
                bounds.center().y,
                bounds.size.height - px(10.),
            );
            // What has been played is lit, and the light falls on what is around it.
            let light = BoxShadow::new(
                px(0.),
                px(0.),
                p.accent
                    .opacity(if p.night { 0.6 } else { 0.3 } * stance.awake),
            )
            .blur_radius(px(9.));
            let round = Corners::all(px(BAR / 2.));
            for (bar, (height, x)) in shape(&name, bars).into_iter().zip(places).enumerate() {
                let x = left + px(x);
                let height = (full * height * stance.height(bar as f32 / bars as f32)).max(px(BAR));
                let area = Bounds::new(point(x, middle - height / 2.), size(px(BAR), height));
                // The bar being played fills from the left.
                let within = (played * bars as f32 - bar as f32).clamp(0., 1.);
                window.paint_quad(fill(area, p.strong).corner_radii(round));
                if within > 0. {
                    window.paint_drop_shadows(area, round, std::slice::from_ref(&light));
                    window.paint_quad(
                        fill(area, p.played.opacity(within * (0.6 + 0.4 * stance.awake)))
                            .corner_radii(round),
                    );
                }
            }
            if let Some(at) = counts_at {
                let reached = played >= at;
                let area = Bounds::new(
                    point(
                        left + px(along(at, width, space) - 2.),
                        bounds.bottom() - px(4.),
                    ),
                    size(px(4.), px(4.)),
                );
                window.paint_quad(
                    fill(area, if reached { p.accent } else { p.muted }).corner_radii(px(2.)),
                );
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waveform_parts_evenly_around_the_middle() {
        for width in [240., 301., 340.] {
            let places = places(width, 60.);
            let (left, right) = places.split_at(places.len() / 2);
            assert_eq!(left.len(), right.len());
            let (last, first) = (left[left.len() - 1] + BAR, right[0]);
            assert!(
                (last - (width - 60.) / 2.).abs() < 0.01
                    && (first - (width + 60.) / 2.).abs() < 0.01
            );
            assert!(left[0] >= 0. && right[right.len() - 1] + BAR <= width + 0.01);
        }
        assert_eq!(
            [0., 0.25, 0.5, 0.75, 1.].map(|at| along(at, 340., 60.)),
            [0., 70., 170., 270., 340.]
        );
    }

    #[test]
    fn a_track_always_looks_like_itself_and_not_like_another() {
        assert_eq!(shape("Chlorine", 80), shape("Chlorine", 80));
        assert_ne!(shape("Chlorine", 80), shape("Number 38", 80));
        assert!(
            shape("", 80)
                .iter()
                .all(|height| (0.08..=1.).contains(height))
        );
    }
}
