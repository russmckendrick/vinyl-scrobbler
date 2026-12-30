//! Draws every screen to PNGs, off the display, for looking over. The records are the
//! demo's, so the pictures can also go to the App Store.
//!
//! ```sh
//! VINYL_SNAPSHOTS=target/snapshots cargo test --test snapshots
//! ```
//!
//! With `VINYL_COVER=some.jpg` as well, it draws only the player, with that on the sleeve.
//!
//! With `VINYL_FILM=target/film` it draws every change of page as a strip of frames.
//!
//! With `VINYL_APP_STORE` it draws them as posters for the App Store: see
//! `scripts/screenshots.sh`. With neither it draws the player once, to check that drawing
//! works.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, BoxShadow, Context, Entity, FontWeight, HeadlessAppContext, RenderImage,
    ScrollDelta, Window, div, hsla, img, linear_color_stop, linear_gradient, point, px, rgb, size,
};
use image::{DynamicImage, Frame, Rgba, RgbaImage};
use vinyl_scrobbler::apple::Fault;
use vinyl_scrobbler::assets::AppAssets;
use vinyl_scrobbler::settings::{self, Theme};
use vinyl_scrobbler::shell::{self, Shell};
use vinyl_scrobbler::tray::{self, Choice};
use vinyl_scrobbler::{begin, demo};

/// One run of the app, off the display.
struct Stage {
    cx: HeadlessAppContext,
    shell: Entity<Shell>,
}

impl Stage {
    fn new(signed_in: bool, theme: Theme) -> Self {
        demo::start();
        if signed_in {
            demo::sign_in();
        }
        let mut cx = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            Arc::new(AppAssets),
            gpui_kit::platform::current_headless_renderer,
        );
        let shell = cx.update(|cx| {
            begin(false, cx);
            settings::change(cx, |settings| settings.theme = theme);
            shell::start(false, cx).expect("the app starts")
        });
        let mut stage = Self { cx, shell };
        stage.settle();
        stage
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        // Long enough for every transition to end.
        self.cx.advance_clock(Duration::from_millis(1500));
        self.cx.run_until_parked();
    }

    fn window(&mut self) -> AnyWindowHandle {
        let shell = self.shell.clone();
        self.cx
            .update(|cx| shell.read(cx).window().expect("the window is open").0)
    }

    fn act(&mut self, act: impl FnOnce(&mut Window, &mut App)) -> &mut Self {
        let window = self.window();
        self.cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                act(window, cx);
            })
            .expect("the window is open");
        self.settle();
        self
    }

    fn choose(&mut self, choice: Choice) -> &mut Self {
        let shell = self.shell.clone();
        self.cx
            .update(|cx| shell.update(cx, |shell, cx| shell.choose(choice, cx)));
        self.settle();
        self
    }

    /// The window is laid out afresh when it opens, at the size it was when it closed.
    fn resize(&mut self, (width, height): (f32, f32)) -> &mut Self {
        self.act(|window, _| window.resize(size(px(width), px(height))));
        self.choose(Choice::Window).choose(Choice::Window)
    }

    /// Finds the demo's album and puts it on.
    fn put_on(&mut self) -> &mut Self {
        self.search("marlowe last orders");
        self.act(|window, cx| window.click(("hit", 100_001u64), cx))
    }

    fn search(&mut self, text: &'static str) -> &mut Self {
        self.choose(Choice::LoadAlbum);
        self.act(|window, cx| {
            window.press("cmd-a", cx);
            window.input(text, cx);
            window.press("enter", cx);
        })
    }

    fn pass(&mut self, seconds: u64) -> &mut Self {
        demo::pass(Duration::from_secs(seconds));
        self.settle();
        self
    }

    fn picture(&mut self) -> RgbaImage {
        let window = self.window();
        // Pictures that arrived since the last frame are drawn on the next.
        for _ in 0..2 {
            self.cx
                .update_window(window, |_, window, cx| window.render_frame(cx))
                .expect("the window is open");
        }
        self.cx
            .capture_screenshot(window)
            .expect("the window can be drawn")
    }

    fn draw(&mut self, name: &str) {
        let picture = self.picture();
        assert!(
            picture
                .pixels()
                .any(|pixel| pixel != picture.get_pixel(0, 0)),
            "{name} is blank"
        );
        if let Some(folder) = std::env::var_os("VINYL_SNAPSHOTS") {
            save(&picture, folder, name);
        }
        println!("drew {name}");
    }
}

/// Every change of page, as a strip of frames 40 milliseconds apart.
fn film(folder: &OsStr, theme: Theme, name: &str) {
    let mut stage = Stage::new(true, theme);
    // All of them, or those with this in their names.
    let only = std::env::args().nth(2).unwrap_or_default();
    let film = |stage: &mut Stage, tag: &str, act: &dyn Fn(&mut Stage)| {
        act(stage);
        if !tag.contains(&only) {
            return stage.settle();
        }
        let frames: Vec<_> = (0..16)
            .map(|_| {
                stage.cx.run_until_parked();
                let frame = stage.picture();
                stage.cx.advance_clock(Duration::from_millis(40));
                DynamicImage::ImageRgba8(frame).resize(
                    230,
                    400,
                    image::imageops::FilterType::Triangle,
                )
            })
            .collect();
        stage.settle();
        let mut strip = RgbaImage::from_pixel(8 * 234, 2 * 404, Rgba([128, 128, 128, 255]));
        for (at, frame) in (0i64..).zip(&frames) {
            image::imageops::overlay(&mut strip, frame, at % 8 * 234, at / 8 * 404);
        }
        save(&strip, folder.to_owned(), &format!("{name}-{tag}"));
        println!("filmed {name}-{tag}");
    };
    let choose = |choice: Choice| {
        move |stage: &mut Stage| {
            let shell = stage.shell.clone();
            stage
                .cx
                .update(|cx| shell.update(cx, |shell, cx| shell.choose(choice, cx)));
        }
    };
    let press = |keys: &'static [&'static str]| {
        move |stage: &mut Stage| {
            let window = stage.window();
            let pressed = stage.cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                for key in keys {
                    match key.strip_prefix("text:") {
                        Some(text) => window.input(text, cx),
                        None => window.press(key, cx),
                    }
                }
            });
            pressed.expect("the window is open");
        }
    };
    film(&mut stage, "1-start-to-listen", &choose(Choice::Listen));
    film(&mut stage, "2-listen-to-start", &press(&["escape"]));
    film(&mut stage, "3-start-to-find", &choose(Choice::LoadAlbum));
    film(
        &mut stage,
        "4-find-to-found",
        &press(&["text:marlowe", "enter"]),
    );
    film(&mut stage, "5-found-to-player", &|stage| {
        let window = stage.window();
        let clicked = stage.cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("hit", 100_001u64), cx);
        });
        clicked.expect("the window is open");
    });
    film(&mut stage, "6-player-to-find", &choose(Choice::LoadAlbum));
    film(&mut stage, "7-find-to-player", &press(&["escape"]));
    film(
        &mut stage,
        "8-player-to-settings",
        &choose(Choice::Settings),
    );
    film(&mut stage, "9-settings-to-listen", &choose(Choice::Listen));
    film(&mut stage, "listen-to-about", &choose(Choice::About));
    film(&mut stage, "about-to-player", &press(&["escape"]));
    film(&mut stage, "player-to-about", &choose(Choice::About));
    demo::set_slow(true);
    // The field has to be there before it can be typed in.
    choose(Choice::LoadAlbum)(&mut stage);
    stage.settle();
    film(
        &mut stage,
        "a-player-without-a-sleeve",
        &press(&["cmd-a", "text:100005", "enter"]),
    );
    film(&mut stage, "b-its-sleeve-comes", &|_| demo::set_slow(false));
}

fn save(picture: &RgbaImage, folder: OsString, name: &str) {
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    // The App Store takes no pictures with transparency.
    let opaque = DynamicImage::ImageRgba8(picture.clone()).into_rgb8();
    opaque
        .save(folder.join(format!("{name}.png")))
        .expect("the picture can be written");
}

/// The posters' backgrounds are the colours of the app's icon.
const CORAL: (u32, u32) = (0xd2453a, 0x9b2a43);
const NAVY: (u32, u32) = (0x35295f, 0x17112c);
const AMBER: (u32, u32) = (0xffc65a, 0xf2705a);
const INDIGO: (u32, u32) = (0x574a9e, 0x2b1f4e);

/// A window or two under a line about them, the size the App Store asks for.
struct Poster {
    line: &'static str,
    more: &'static str,
    colours: (u32, u32),
    windows: Vec<Arc<RenderImage>>,
}

impl Render for Poster {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let windows = self.windows.iter().map(|picture| {
            let lights = [0xff5f57, 0xfebc2e, 0x28c840]
                .map(|colour| div().size(px(12.)).rounded_full().bg(rgb(colour)));
            let shadow =
                BoxShadow::new(px(0.), px(24.), hsla(0., 0., 0., 0.45)).blur_radius(px(60.));
            div()
                .relative()
                .w(px(397.))
                .h(px(690.))
                .rounded(px(14.))
                .shadow(vec![shadow])
                .child(img(picture.clone()).size_full().rounded(px(14.)))
                .child(
                    div()
                        .absolute()
                        .top(px(15.))
                        .left(px(15.))
                        .flex()
                        .gap(px(8.))
                        .children(lights),
                )
        });
        let (from, to) = self.colours;
        // Dark words on the light one.
        let ink = rgb(if from == AMBER.0 { 0x2a0f1e } else { 0xffffff });
        // The grooves go round the middle of the windows, which is here however many there are.
        let grooves = (0..22u8).map(|line| {
            let (radius, out) = (250. + 44. * f32::from(line), f32::from(line) / 21.);
            div()
                .absolute()
                .left(px(952. - radius))
                .top(px(450. - radius))
                .size(px(2. * radius))
                .rounded_full()
                .border_2()
                .border_color(gpui_kit::Hsla::from(ink).opacity(0.26 - 0.2 * out))
        });
        div()
            .relative()
            .overflow_hidden()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(64.))
            .bg(linear_gradient(
                145.,
                linear_color_stop(rgb(from), 0.),
                linear_color_stop(rgb(to), 1.),
            ))
            .text_color(ink)
            .children(grooves)
            .child(
                div()
                    .w(px(400.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(
                        div()
                            .text_size(px(52.))
                            .line_height(px(58.))
                            .font_weight(FontWeight::BOLD)
                            .child(self.line),
                    )
                    .child(
                        div()
                            .text_size(px(21.))
                            .line_height(px(31.))
                            .opacity(0.9)
                            .child(self.more),
                    ),
            )
            .child(div().flex().gap(px(28.)).children(windows))
    }
}

fn poster(
    name: &str,
    line: &'static str,
    more: &'static str,
    colours: (u32, u32),
    windows: Vec<RgbaImage>,
    folder: &OsStr,
) {
    let mut stage = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AppAssets),
        gpui_kit::platform::current_headless_renderer,
    );
    let windows = windows
        .into_iter()
        .map(|mut picture| {
            // GPUI draws with blue first.
            picture.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
            Arc::new(RenderImage::new(vec![Frame::new(picture)]))
        })
        .collect();
    let window = stage
        .open_window(size(px(1440.), px(900.)), |_, cx| {
            cx.new(|_| Poster {
                line,
                more,
                colours,
                windows,
            })
        })
        .expect("a window");
    stage.run_until_parked();
    let picture = stage
        .capture_screenshot(window.into())
        .expect("the window can be drawn");
    assert_eq!(picture.dimensions(), (2880, 1800));
    save(&picture, folder.to_owned(), name);
    println!("drew {name}");
}

fn app_store(folder: &OsStr) {
    let playing = |theme| {
        let mut stage = Stage::new(true, theme);
        stage
            .put_on()
            .choose(Choice::Toggle)
            .pass(140)
            .pass(120)
            .pass(80);
        stage
    };
    let (mut dark, mut light) = (playing(Theme::Dark), playing(Theme::Light));
    poster(
        "1-player",
        "Put a record on.",
        "Vinyl Scrobbler follows along, track by track and side by side, and tells Last.fm what you’re playing.",
        CORAL,
        vec![dark.picture()],
        folder,
    );
    let found = light.search("marlowe").picture();
    poster(
        "2-find",
        "Find your own pressing.",
        "Search Discogs by artist or album, or paste a link to the exact release on your shelf.",
        NAVY,
        vec![found],
        folder,
    );
    let heard = dark.choose(Choice::Listen).picture();
    poster(
        "3-listen",
        "Or just let it listen.",
        "Hold your Mac near the speakers. It works out which record is on, and finds it for you.",
        AMBER,
        vec![heard],
        folder,
    );
    poster(
        "4-themes",
        "Light or dark, in the sleeve’s own colours.",
        "The whole window takes its colours from the artwork.",
        INDIGO,
        vec![
            playing(Theme::Light).picture(),
            playing(Theme::Dark).picture(),
        ],
        folder,
    );
}

fn main() {
    if let Some(folder) = std::env::var_os("VINYL_APP_STORE") {
        return app_store(&folder);
    }
    if let Some(folder) = std::env::var_os("VINYL_FILM") {
        // Both, or the one that is named: they can be filmed at the same time.
        let only = std::env::args().nth(1);
        for (theme, name) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
            if only.as_deref().is_none_or(|only| only == name) {
                film(&folder, theme, name);
            }
        }
        return;
    }
    let all = std::env::var_os("VINYL_SNAPSHOTS").is_some();
    if let Some(folder) = std::env::var_os("VINYL_SNAPSHOTS") {
        // The menu bar icon, on a light menu bar.
        let mut bar = RgbaImage::from_pixel(120, 60, Rgba([235, 235, 235, 255]));
        for (x, playing) in [(8, false), (68, true)] {
            let icon =
                RgbaImage::from_raw(44, 44, tray::record(44, playing)).expect("44 pixels square");
            image::imageops::overlay(&mut bar, &icon, x, 8);
        }
        save(&bar, folder, "menu-bar");
    }
    for (theme, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let mut stage = Stage::new(true, theme);
        if all {
            stage.draw(&format!("{name}-empty"));
        }
        stage.put_on();
        stage.act(|window, cx| window.click(("track", 0usize), cx));
        stage.pass(140).pass(120).pass(62);
        stage.draw(&format!("{name}-playing"));
        if !all {
            return;
        }
        if std::env::var_os("VINYL_COVER").is_some() {
            continue;
        }
        let down = ScrollDelta::Pixels(point(px(0.), px(-2000.)));
        stage.act(|window, cx| window.scroll("tracks", down, cx));
        stage.act(|window, cx| window.click("scrobble-all", cx));
        stage.draw(&format!("{name}-scrobble-all"));
        stage.act(|window, cx| window.click("scrobble-all-yes", cx));
        stage.pass(1).draw(&format!("{name}-scrobbled"));
        stage.act(|window, cx| window.click(("track", 5usize), cx));
        stage.pass(62);
        stage
            .resize(shell::SMALLEST)
            .draw(&format!("{name}-smallest"));
        stage.resize(shell::SIZE);
        stage.choose(Choice::Toggle).draw(&format!("{name}-paused"));
        stage.search("marlowe").draw(&format!("{name}-search"));
        stage.search("nothing").draw(&format!("{name}-search-none"));
        stage
            .choose(Choice::Listen)
            .draw(&format!("{name}-listen-found"));
        stage
            .resize(shell::SMALLEST)
            .choose(Choice::Listen)
            .draw(&format!("{name}-listen-smallest"));
        stage.resize(shell::SIZE);
        stage
            .choose(Choice::Settings)
            .draw(&format!("{name}-settings"));
        stage.choose(Choice::About).draw(&format!("{name}-about"));
        stage
            .resize(shell::SMALLEST)
            .choose(Choice::About)
            .draw(&format!("{name}-about-smallest"));
        stage.resize(shell::SIZE);

        // The window in the colours of every sleeve there is.
        for id in 100_001..=100_006u64 {
            let mut stage = Stage::new(true, theme);
            stage.search("marlowe");
            stage.act(|window, cx| window.click(("hit", id), cx));
            stage.act(|window, cx| window.click(("track", 0usize), cx));
            stage.pass(95).draw(&format!("{name}-sleeve-{id}"));
        }

        let mut stage = Stage::new(false, theme);
        stage.draw(&format!("{name}-empty-signed-out"));
        stage
            .resize(shell::SMALLEST)
            .draw(&format!("{name}-empty-smallest"));
        stage.resize(shell::SIZE);
        stage
            .choose(Choice::LoadAlbum)
            .draw(&format!("{name}-search-start"));
        stage
            .choose(Choice::Settings)
            .draw(&format!("{name}-signed-out"));
        // The longest there is to say, in the least room to say it.
        demo::hear_nothing(Fault::Denied("".into()));
        stage
            .resize(shell::SMALLEST)
            .choose(Choice::Listen)
            .draw(&format!("{name}-listen-denied"));
        stage.resize(shell::SIZE);
        demo::set_offline(true);
        stage
            .search("marlowe")
            .draw(&format!("{name}-search-offline"));
    }
}
