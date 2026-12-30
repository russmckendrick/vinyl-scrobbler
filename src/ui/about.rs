//! About: which version this is, who made it, and whose data it uses.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, div, px};

use super::bits::Sign;
use super::{BAR, PlayerWindow, bits, look};
use crate::assets::{APPLE_MUSIC, DISCOGS, LASTFM, LOGO, PADLOCK, SHAZAM};

/// How deep the hood is on this page, which has the app's name on it.
pub const HOOD: f32 = BAR + 138.;
/// How far under it the links are. The grooves go behind them.
const UNDER: f32 = 30.;

/// Somewhere to go: what it is called, what is there, its icon and its address.
type Link = (&'static str, &'static str, Sign, &'static str);

const OURS: [Link; 2] = [
    (
        "Website",
        "vinyl-scrobbler.app",
        Sign::Coloured(LOGO),
        "https://www.vinyl-scrobbler.app/",
    ),
    (
        "Privacy",
        "How your information is handled",
        Sign::Coloured(PADLOCK),
        "https://www.vinyl-scrobbler.app/privacy-policy/",
    ),
];

const THEIRS: [Link; 4] = [
    (
        "Last.fm",
        "Scrobbling, track information and artwork",
        Sign::Coloured(LASTFM),
        "https://www.last.fm/",
    ),
    (
        "Discogs",
        "Records, track lists and artwork",
        Sign::Coloured(DISCOGS),
        "https://www.discogs.com/",
    ),
    (
        "Apple Music",
        "Artwork",
        Sign::Coloured(APPLE_MUSIC),
        "https://music.apple.com/",
    ),
    (
        "Shazam",
        "Music recognition",
        Sign::Coloured(SHAZAM),
        "https://www.shazam.com/",
    ),
];

fn links(links: &'static [Link], cx: &App) -> impl IntoElement {
    let muted = look::palette(cx).muted;
    let rows = links
        .iter()
        .enumerate()
        .map(|(index, &(name, meaning, sign, page))| {
            bits::link_row(name, sign, name, Some(meaning), cx)
                .when(index == 0, |row| row.border_t_0())
                .child(
                    Icon::new(IconName::ArrowUpRight)
                        .size(px(14.))
                        .text_color(muted),
                )
                .on_click(move |_, _, cx| cx.open_url(page))
        });
    bits::panel(cx).children(rows.collect::<Vec<_>>())
}

impl PlayerWindow {
    pub(super) fn about(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let name = v_flex()
            .w_full()
            .flex_none()
            .h(px(HOOD - BAR + UNDER))
            .pt(px(18.))
            .items_center()
            .text_center()
            .text_color(p.on_hood)
            .child(bits::title("name", "Vinyl Scrobbler", 34.).text_color(p.on_hood))
            .child(
                div()
                    .pt_1()
                    .text_sm()
                    .child("A simple Last.fm scrobbler for vinyl records."),
            )
            .child(div().id("version").pt_2().text_xs().child(concat!(
                "Version ",
                env!("CARGO_PKG_VERSION"),
                ", by Russ McKendrick"
            )));
        let page = v_flex()
            .w_full()
            .child(links(&OURS, cx))
            .child(
                div()
                    .pt_6()
                    .pb_2()
                    .px_1()
                    .child(bits::heading("With thanks to", cx)),
            )
            .child(links(&THEIRS, cx))
            // Discogs asks for this, in these words.
            .child(div().pt_5().text_center().child(bits::note(
                "This application uses Discogs’ API but is not affiliated with, sponsored or endorsed by Discogs. ‘Discogs’ is a trademark of Zink Media, LLC.",
                cx,
            )));
        v_flex().size_full().child(name).child(
            div().flex_1().min_h_0().w_full().child(bits::scroller(
                "about-page",
                &self.page_scroll,
                page,
            )),
        )
    }
}
