//! Before there is a record on: a field to say what is about to be played, and a button to
//! have it listened for.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, FontWeight, div, px};

use super::search::FIELD;
use super::{Page, PlayerWindow, bits, look};

impl PlayerWindow {
    /// How tall this page needs its sheet to be.
    pub(super) fn start_sheet(&self, cx: &App) -> f32 {
        if self.player.read(cx).is_signed_in() {
            250.
        } else {
            282.
        }
    }

    pub(super) fn start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let signed_in = self.player.read(cx).is_signed_in();
        v_flex().size_full().child(div().flex_1()).child(
            bits::on_sheet(self.start_sheet(cx))
                .child(bits::title("empty", "Put a record on", 30.))
                .child(
                    div()
                        .pt(px(2.))
                        .line_height(px(22.))
                        .text_color(look::palette(cx).muted)
                        .child("Say what you’re playing, or let your Mac listen."),
                )
                // The field goes here, but isn't of this page alone.
                .child(div().w_full().flex_none().h(px(FIELD + 16.)))
                .child(
                    bits::pill("start-listen")
                        .primary()
                        .w_full()
                        .mt(px(10.))
                        .accessibility_label("Listen")
                        .tooltip("Hold your Mac near the speakers  ⇧⌘L")
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Icon::new(IconName::Mic).size(px(18.)))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child("Listen")),
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.go(Page::Listen, window, cx)),
                        ),
                )
                .when(!signed_in, |sheet| sheet.child(self.sign_in_first(cx))),
        )
    }

    /// Nothing can be scrobbled for nobody, and it is better known before the needle is down.
    fn sign_in_first(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        h_flex()
            .w_full()
            .pt(px(14.))
            .justify_center()
            .gap_1()
            .text_sm()
            .text_color(p.muted)
            .child("Nothing is scrobbled until you")
            .child(
                Button::new("empty-sign-in")
                    .link()
                    .h(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .label("sign in to Last.fm")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.go(Page::Settings, window, cx)),
                    ),
            )
    }
}
