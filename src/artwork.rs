//! Pictures: fetched, decoded off the main thread, and turned into everything a sleeve is
//! drawn with.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext as _, AsyncApp, Context, Hsla, RenderImage, hsla};
use image::imageops::{self, FilterType};
use image::{DynamicImage, Frame, RgbaImage};

use crate::http::{self, Request};

/// Twice the size a sleeve is drawn at, for a Retina display.
pub const SLEEVE: u32 = 640;
/// As many pixels as the sleeve has on a Retina display. A smaller picture looks soft.
pub const SHARP: u32 = 472;
const THUMB: u32 = 112;
/// How long to leave it before asking for a picture again.
const AGAIN: Duration = Duration::from_millis(800);
/// Enough results' worth. Only an evening of searching gets there.
const THUMBS_KEPT: usize = 300;

/// What the window is coloured with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    /// The artwork's strongest colour.
    pub main: Hsla,
    /// The strongest that is nothing like it, if there is one.
    pub other: Option<Hsla>,
}

/// An album's artwork, and what is made from it.
#[derive(Clone)]
pub struct Sleeve {
    pub sharp: Arc<RenderImage>,
    /// For the Blur Artwork setting.
    pub blurred: Arc<RenderImage>,
    /// `None` if it has hardly any colour.
    pub colours: Option<Colours>,
    /// How many pixels along each side the sharp one has.
    pub edge: u32,
}

impl Sleeve {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let picture = image::load_from_memory(bytes).ok()?;
        let square = squared(&picture, SLEEVE);
        // A small picture blurs quickly, and the GPU smooths it as it scales it up.
        let small = imageops::resize(&square, 96, 96, FilterType::Triangle);
        Some(Self {
            colours: colours(&small),
            edge: square.width(),
            blurred: drawable(imageops::blur(&small, 5.)),
            sharp: drawable(square),
        })
    }
}

/// The middle of a picture as a square, shrunk to `edge` if it is larger.
fn squared(picture: &DynamicImage, edge: u32) -> RgbaImage {
    let side = picture.width().min(picture.height());
    let middle = picture.crop_imm(
        (picture.width() - side) / 2,
        (picture.height() - side) / 2,
        side,
        side,
    );
    if side > edge {
        middle
            .resize_exact(edge, edge, FilterType::Triangle)
            .into_rgba8()
    } else {
        middle.into_rgba8()
    }
}

/// As GPUI draws it, which is with blue first.
fn drawable(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

/// The hue there is most of, counting vivid pixels for more, and the next that is well away
/// from it. `None` for a picture with hardly any colour.
fn colours(picture: &RgbaImage) -> Option<Colours> {
    /// Hues that are much the same.
    #[derive(Clone, Copy, Default)]
    struct Slice {
        pixels: f32,
        weight: f32,
        /// These two are times the weight.
        turn: f32,
        vivid: f32,
    }

    impl Slice {
        fn turn(self) -> f32 {
            self.turn / self.weight
        }

        fn colour(self) -> Hsla {
            hsla(
                self.turn(),
                (self.vivid / self.weight).clamp(0., 1.),
                0.5,
                1.,
            )
        }
    }

    const SLICES: usize = 24;
    let mut slices = [Slice::default(); SLICES];
    for pixel in picture.pixels() {
        let [r, g, b, _] = pixel.0.map(|c| f32::from(c) / 255.);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let range = high - low;
        if range < 0.08 {
            continue;
        }
        let turn = if high == r {
            ((g - b) / range).rem_euclid(6.)
        } else if high == g {
            (b - r) / range + 2.
        } else {
            (r - g) / range + 4.
        } / 6.;
        let weight = range * range;
        let slice = &mut slices[((turn * SLICES as f32) as usize).min(SLICES - 1)];
        slice.pixels += 1.;
        slice.weight += weight;
        slice.turn += weight * turn;
        slice.vivid += weight * range / high;
    }
    let whole = (picture.width() * picture.height()) as f32;
    let heaviest = |a: &Slice, b: &Slice| a.weight.total_cmp(&b.weight);
    let main = slices
        .into_iter()
        .max_by(heaviest)
        .filter(|slice| slice.weight / whole > 0.002)?
        .colour();
    // The other only has to be there to be seen, however faded it is.
    let other = slices
        .into_iter()
        .filter(|slice| slice.pixels / whole > 0.008)
        .filter(|slice| {
            let apart = (slice.turn() - main.h).abs();
            apart.min(1. - apart) > 1. / 7.
        })
        .max_by(heaviest)
        .map(Slice::colour);
    Some(Colours { main, other })
}

/// Asks for a picture, and once more if there was no answer: the connection may only have
/// been dropped, and nothing else will ask for it again.
async fn fetch(url: &str, cx: &AsyncApp) -> Option<Vec<u8>> {
    let mut answer = http::send(Request::get(url)).await;
    if let Err(error) = &answer {
        tracing::debug!("{url}: {}", error.0);
        cx.background_executor().timer(AGAIN).await;
        answer = http::send(Request::get(url)).await;
    }
    answer
        .ok()
        .filter(|answer| answer.status == 200)
        .map(|answer| answer.body)
}

/// Fetches and decodes an album's artwork. `None` if it isn't there or isn't a picture.
pub async fn sleeve(url: &str, cx: &AsyncApp) -> Option<Sleeve> {
    let bytes = fetch(url, cx).await?;
    cx.background_spawn(async move { Sleeve::decode(&bytes) })
        .await
}

/// A small picture, as it is and out of focus.
#[derive(Clone)]
pub struct Thumb {
    pub sharp: Arc<RenderImage>,
    pub blurred: Arc<RenderImage>,
}

/// Small pictures by address, fetched when they are first drawn.
#[derive(Default)]
pub struct Thumbs {
    /// `None` until it arrives, and for good if it never does.
    known: HashMap<String, Option<Thumb>>,
}

impl Thumbs {
    pub fn get(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Thumb> {
        if url.is_empty() {
            return None;
        }
        if let Some(known) = self.known.get(url) {
            return known.clone();
        }
        if self.known.len() >= THUMBS_KEPT {
            for thumb in std::mem::take(&mut self.known).into_values().flatten() {
                cx.drop_image(thumb.sharp, None);
                cx.drop_image(thumb.blurred, None);
            }
        }
        self.known.insert(url.to_owned(), None);
        let url = url.to_owned();
        cx.spawn(async move |thumbs, cx| {
            let bytes = fetch(&url, cx).await?;
            let decode = move || {
                let small = squared(&image::load_from_memory(&bytes).ok()?, THUMB);
                Some(Thumb {
                    blurred: drawable(imageops::blur(&small, 9.)),
                    sharp: drawable(small),
                })
            };
            let thumb = cx.background_spawn(async move { decode() }).await?;
            let arrived = |thumbs: &mut Self, cx: &mut Context<Self>| {
                thumbs.known.insert(url, Some(thumb));
                cx.notify();
            };
            thumbs.update(cx, arrived).ok()
        })
        .detach();
        None
    }
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    #[test]
    fn the_strongest_colours_are_found_and_grey_has_none() {
        let mut picture = RgbaImage::from_pixel(40, 40, Rgba([128, 128, 128, 255]));
        assert_eq!(colours(&picture), None);
        for x in 0..12 {
            for y in 0..40 {
                picture.put_pixel(x, y, Rgba([20, 40, 230, 255]));
            }
        }
        picture.put_pixel(39, 39, Rgba([255, 0, 0, 255]));
        let found = colours(&picture).expect("a colour");
        assert!((0.6..0.7).contains(&found.main.h), "{found:?}");
        // One red pixel is not enough to colour a window with, and nor is another blue.
        assert_eq!(found.other, None);
        for y in 0..40 {
            picture.put_pixel(20, y, Rgba([20, 90, 230, 255]));
            picture.put_pixel(30, y, Rgba([230, 120, 20, 255]));
        }
        let orange = colours(&picture).and_then(|found| found.other);
        assert!(
            orange.is_some_and(|orange| (0.05..0.1).contains(&orange.h)),
            "{orange:?}"
        );
    }

    #[test]
    fn a_wide_picture_is_cut_to_a_square_and_shrunk() {
        let wide = DynamicImage::ImageRgba8(RgbaImage::new(900, 300));
        assert_eq!(squared(&wide, 200).dimensions(), (200, 200));
        assert_eq!(squared(&wide, 800).dimensions(), (300, 300));
    }

    #[test]
    fn what_is_not_a_picture_is_no_sleeve() {
        assert!(Sleeve::decode(b"<html>").is_none());
    }
}
