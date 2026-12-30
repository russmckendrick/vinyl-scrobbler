//! Settings: the Last.fm account, and how the app looks and speaks up.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ObjectFit, SharedString, div, img, px};

use super::{Page, PlayerWindow, bits, look};
use crate::lastfm::Profile;
use crate::player::Account;
use crate::settings::{self, Theme};

/// How deep the hood is on this page, to the middle of the portrait.
pub const HOOD: f32 = super::BAR + ABOVE + PORTRAIT / 2.;
/// How large the portrait is, and how far under the bar.
pub const PORTRAIT: f32 = 96.;
pub const ABOVE: f32 = 14.;
const JOIN: &str = "https://www.last.fm/join";

/// `48213` as `48,213`.
fn grouped(number: u32) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + 4);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The month and year of a moment in Unix time, as `Nov 2006`.
fn month(unix: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Howard Hinnant's `civil_from_days`, for dates after 1970.
    let days = unix / 86_400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let from_march = (5 * (day - (365 * year + year / 4 - year / 100)) + 2) / 153;
    let month = (from_march + 2) % 12;
    let year = year + era * 400 + u64::from(month < 2);
    format!("{} {year}", MONTHS[month as usize])
}

impl PlayerWindow {
    pub(super) fn settings(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let kept = settings::get(cx);
        let theme = Theme::ALL
            .iter()
            .position(|theme| *theme == kept.theme)
            .unwrap_or(0);
        let themes = TabBar::new("theme")
            .segmented()
            .small()
            .selected_index(theme)
            .children(Theme::ALL.map(|theme| Tab::new().label(theme.label())))
            .on_click(|index, _, cx| {
                if let Some(theme) = Theme::ALL.get(*index) {
                    settings::change(cx, |settings| settings.theme = *theme);
                }
            });
        let switch = |id: &'static str, on: bool, label: &'static str| {
            Switch::new(id).checked(on).accessibility_label(label)
        };
        let general = bits::panel(cx)
            .child(
                bits::row(true, cx)
                    .child(bits::lead(IconName::Contrast, cx))
                    .child(bits::explained("Theme", "System follows your Mac", cx))
                    .child(themes),
            )
            .child(
                bits::row(false, cx)
                    .child(bits::lead(IconName::Bell, cx))
                    .child(bits::explained(
                        "Notifications",
                        "Say what’s playing as each track starts",
                        cx,
                    ))
                    .child(
                        switch("notify", kept.notify, "Show notifications").on_change(
                            |on, _, cx| settings::change(cx, |settings| settings.notify = *on),
                        ),
                    ),
            )
            .child(
                bits::row(false, cx)
                    .child(bits::lead(IconName::Blend, cx))
                    .child(bits::explained(
                        "Blur artwork",
                        "Soften every sleeve on the screen",
                        cx,
                    ))
                    .child(
                        switch("blur", kept.blur, "Blur artwork").on_change(|on, _, cx| {
                            settings::change(cx, |settings| settings.blur = *on)
                        }),
                    ),
            )
            .child(
                bits::link_row(
                    "about",
                    IconName::Info.into(),
                    "About Vinyl Scrobbler",
                    None,
                    cx,
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(14.))
                        .text_color(look::palette(cx).muted),
                )
                .on_click(cx.listener(|this, _, window, cx| this.go(Page::About, window, cx))),
            );
        let account = self.account(cx);
        let page = v_flex().w_full().gap_6().child(account).child(general);
        v_flex().size_full().child(self.portrait(cx)).child(
            div().flex_1().min_h_0().w_full().child(bits::scroller(
                "settings-page",
                &self.page_scroll,
                page,
            )),
        )
    }

    /// Whoever is signed in, over the edge of the hood where a cover would be.
    fn portrait(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let account = self.player.read(cx).account();
        let connecting = matches!(account, Account::Connecting { .. });
        let url = match account {
            Account::SignedIn { profile, .. } => {
                profile.as_ref().and_then(|profile| profile.picture.clone())
            }
            _ => None,
        };
        let picture = url.and_then(|url| self.thumbs.update(cx, |thumbs, cx| thumbs.get(&url, cx)));
        h_flex()
            .w_full()
            .flex_none()
            .justify_center()
            .pt(px(ABOVE))
            .child(
                div()
                    .relative()
                    .size(px(PORTRAIT))
                    .rounded_full()
                    .bg(p.panel)
                    .p(px(4.))
                    .shadow(vec![bits::shadow(
                        if p.night { 0.45 } else { 0.25 },
                        8.,
                        22.,
                    )])
                    .child(if connecting {
                        div()
                            .relative()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Spinner::new().with_size(px(40.)).color(p.accent))
                            .into_any_element()
                    } else if let Some(picture) = picture {
                        img(picture.sharp)
                            .size_full()
                            .rounded_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(super::record::hood(p))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::User)
                                    .size(px(46.))
                                    .text_color(p.on_hood),
                            )
                            .into_any_element()
                    }),
            )
    }

    fn account(&self, cx: &mut Context<Self>) -> AnyElement {
        let middle = || v_flex().w_full().items_center().text_center();
        let pill = |button: Button| button.h(px(38.)).px_5().rounded(px(19.));
        match self.player.read(cx).account() {
            Account::SignedOut { why } => {
                let why = why.clone();
                middle()
                    .gap_4()
                    .children(why.map(|why| bits::trouble("signed-out", why, cx)))
                    .child(
                        middle()
                            .gap_1()
                            .child(bits::title("invited", "Scrobble what you play", 23.))
                            .child(bits::note("Last.fm opens in your browser and asks whether to allow Vinyl Scrobbler. The app never sees your password.", cx).max_w(px(330.))),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                pill(Button::new("sign-in").primary().label("Sign In with Last.fm"))
                                    .on_click(cx.listener(|this, _, _, cx| this.player.update(cx, |player, cx| player.sign_in(cx)))),
                            )
                            .child(pill(Button::new("join").label("Create an Account")).on_click(|_, _, cx| cx.open_url(JOIN))),
                    )
                    .into_any_element()
            }
            Account::Connecting { page } => {
                let page = page.clone();
                middle()
                    .gap_4()
                    .child(
                        middle()
                            .gap_1()
                            .child(bits::title("connecting", "Waiting for Last.fm…", 23.))
                            .child(bits::note("Choose “Yes, allow access” on the page that opened in your browser. This window notices by itself.", cx).max_w(px(330.))),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .children(page.map(|page| {
                                pill(Button::new("open-again").label("Open the Page Again")).on_click(move |_, _, cx| cx.open_url(&page))
                            }))
                            .child(pill(Button::new("cancel").ghost().label("Cancel")).on_click(
                                cx.listener(|this, _, _, cx| this.player.update(cx, |player, cx| player.cancel_sign_in(cx))),
                            )),
                    )
                    .into_any_element()
            }
            Account::SignedIn { profile, .. } => {
                let profile = profile.clone();
                self.signed_in(profile, cx).into_any_element()
            }
        }
    }

    fn signed_in(&self, profile: Option<Profile>, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let name = profile
            .as_ref()
            .map_or_else(|| "Signed in".into(), |profile| profile.name.clone());
        let page = profile
            .as_ref()
            .map(|profile| format!("https://www.last.fm/user/{}", profile.name));
        let real_name = profile
            .as_ref()
            .and_then(|profile| profile.real_name.clone());
        let waiting = self.player.read(cx).unsent();
        let fact = |value: String, name: &'static str| {
            v_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .child(div().text_lg().font_semibold().child(value))
                .child(div().text_xs().text_color(p.muted).child(name))
        };
        let small = |button: Button| button.small().h(px(30.)).px_3().rounded(px(15.));
        v_flex()
            .w_full()
            .items_center()
            .gap_4()
            .child(
                v_flex()
                    .w_full()
                    .items_center()
                    .child(bits::title("username", name, 25.).truncate())
                    .children(real_name.map(|name| {
                        div()
                            .text_sm()
                            .max_w_full()
                            .text_color(p.muted)
                            .truncate()
                            .child(SharedString::from(name))
                    })),
            )
            .children(profile.map(|profile| {
                h_flex()
                    .w_full()
                    .child(fact(grouped(profile.scrobbles), "Scrobbles"))
                    .children(profile.joined.map(|joined| fact(month(joined), "Joined")))
                    .when(waiting > 0, |facts| {
                        facts.child(fact(grouped(waiting as u32), "Waiting to go"))
                    })
            }))
            .child(
                h_flex()
                    .gap_2()
                    .children(page.map(|page| {
                        small(
                            Button::new("profile")
                                .icon(IconName::ArrowUpRight)
                                .label("Your Last.fm Page"),
                        )
                        .on_click(move |_, _, cx| cx.open_url(&page))
                    }))
                    .child(
                        small(
                            Button::new("sign-out")
                                .icon(IconName::LogOut)
                                .label("Sign Out"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.player.update(cx, |player, cx| player.sign_out(cx))
                        })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_in_threes() {
        assert_eq!(
            [0, 999, 1000, 48_213, 1_234_567].map(grouped),
            ["0", "999", "1,000", "48,213", "1,234,567"]
        );
    }

    #[test]
    fn months_are_worked_out_from_unix_time() {
        assert_eq!(month(0), "Jan 1970");
        assert_eq!(month(1_164_844_800), "Nov 2006");
        // The last second of a leap February, and the first after it.
        assert_eq!(month(1_709_251_199), "Feb 2024");
        assert_eq!(month(1_709_251_200), "Mar 2024");
        assert_eq!(month(1_735_689_599), "Dec 2024");
        assert_eq!(month(1_735_689_600), "Jan 2025");
    }
}
