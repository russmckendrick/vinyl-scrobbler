//! The small pieces that pages share.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, BoxShadow, Div, ElementId, FontWeight, Img, Role, ScrollHandle, SharedString, Stateful,
    TestSupportExt as _, div, hsla, img, px, rems,
};

use super::look;
use crate::assets::Picture;

/// A page's scrolling body.
pub fn scroller(
    id: impl Into<ElementId>,
    scroll: &ScrollHandle,
    content: impl IntoElement,
) -> impl IntoElement {
    div()
        .relative()
        .size_full()
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(div().w_full().px_6().pt_5().pb_8().child(content)),
        )
        .vertical_scrollbar(scroll)
}

/// How far things are from the sides of the window.
pub const EDGE: f32 = 26.;

/// What a page has on a sheet as tall as this, which `scene` draws.
pub fn on_sheet(tall: f32) -> Div {
    v_flex()
        .w_full()
        .h(px(tall))
        .flex_none()
        .px(px(EDGE))
        .pt(px(24.))
}

/// The large buttons at the foot of a page.
pub fn pill(id: &'static str) -> Button {
    Button::new(id).h(px(50.)).rounded(px(25.))
}

/// A page's own heading, as large as the title of a track.
pub fn title(id: &'static str, text: impl Into<SharedString>, size: f32) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .max_w_full()
        .text_size(px(size))
        .line_height(px(size * 1.2))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

pub fn shadow(alpha: f32, down: f32, spread: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(down), hsla(0., 0., 0., alpha)).blur_radius(px(spread))
}

/// What a row starts with: an icon in one colour, or one that has its own.
#[derive(Clone, Copy)]
pub enum Sign {
    Plain(IconName),
    Coloured(Picture),
}

impl From<IconName> for Sign {
    fn from(icon: IconName) -> Self {
        Self::Plain(icon)
    }
}

/// The icon a row starts with, in the accent's colour if it is a plain one. They all take up the same
/// room, for what comes after them to line up.
pub fn lead(sign: impl Into<Sign>, cx: &App) -> Div {
    div()
        .w(px(26.))
        .h(px(34.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(match sign.into() {
            Sign::Plain(icon) => Icon::new(icon)
                .size(px(22.))
                .text_color(look::palette(cx).accent)
                .into_any_element(),
            Sign::Coloured(its) => picture(its, 24., cx).into_any_element(),
        })
}

/// The name of a part of a list.
pub fn heading(title: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let title = title.into();
    div()
        .id(ElementId::Name(format!("heading-{title}").into()))
        .role(Role::Heading)
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(title)
}

/// The box around a list of rows.
pub fn panel(cx: &App) -> Div {
    v_flex()
        .w_full()
        .rounded(px(18.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .overflow_hidden()
}

/// One row of a panel; every one but the first is ruled off from the last.
pub fn row(first: bool, cx: &App) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .px_4()
        .py_3()
        .when(!first, |row| {
            row.border_t_1().border_color(cx.theme().border)
        })
}

/// A row of a panel that goes somewhere when it is pressed, with what is there under its name.
pub fn link_row(
    id: &'static str,
    sign: Sign,
    name: &'static str,
    meaning: Option<&'static str>,
    cx: &App,
) -> impl StatefulInteractiveElement + ParentElement + Styled + FluentBuilder + IntoElement + use<>
{
    let p = look::palette(cx);
    row(false, cx)
        .id(id)
        .test_support()
        .role(Role::Button)
        .aria_label(name)
        .tab_index(0)
        .cursor_pointer()
        .hover(|row| row.bg(p.well.opacity(0.6)))
        .focus_visible(|row| row.bg(p.well))
        .child(lead(sign, cx))
        .child(match meaning {
            Some(meaning) => explained(name, meaning, cx),
            None => div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        })
}

/// Text that explains, a step quieter than what it explains.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .line_height(rems(1.15))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// An icon in its own colours, for the page it is on.
pub fn picture(picture: Picture, size: f32, cx: &App) -> Img {
    let dark = cx.theme().is_dark();
    img(if dark { picture.dark } else { picture.light })
        .size(px(size))
        .flex_none()
}

/// Small print, after the icon of the company it is about.
pub fn by(theirs: Picture, text: &'static str, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .gap(px(6.))
        .child(picture(theirs, 16., cx))
        .child(note(text, cx))
}

/// Makes small print open a page.
pub fn opens(print: Div, id: &'static str, name: &'static str, page: String) -> impl IntoElement {
    print
        .id(id)
        .test_support()
        .role(Role::Link)
        .aria_label(name)
        .tab_index(0)
        .cursor_pointer()
        .underline()
        .hover(|link| link.opacity(0.75))
        .focus_visible(|link| link.opacity(0.75))
        .on_click(move |_, _, cx| cx.open_url(&page))
}

/// A name with what it means under it.
pub fn explained(name: &'static str, meaning: &'static str, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name))
        .child(note(meaning, cx))
}

/// Something went wrong, said where the person is looking.
pub fn trouble(id: &'static str, text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let (p, text) = (look::palette(cx), text.into());
    h_flex()
        .id(id)
        .role(Role::Alert)
        .aria_label(text.clone())
        .w_full()
        .items_start()
        .gap_2()
        .p_3()
        .rounded(cx.theme().radius)
        .bg(p.red.opacity(0.1))
        .text_sm()
        .child(
            Icon::new(IconName::TriangleAlert)
                .size(px(15.))
                .mt(px(2.))
                .flex_none()
                .text_color(p.red),
        )
        .child(div().flex_1().min_w_0().child(text))
}
