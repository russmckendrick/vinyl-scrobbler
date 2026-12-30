//! Finding an album on Discogs.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Focusable as _, ObjectFit, Role, ScrollHandle,
    SharedString, Subscription, Task, TestSupportExt as _, Window, div, img, px,
};

use super::motion::{Change, ramp};
use super::{BAR, bits, look, record, scene};
use crate::artwork::Thumbs;
use crate::discogs::{Hit, Wanted};
use crate::player::{Found, Player, find};
use crate::settings;

/// How tall the field is.
pub const FIELD: f32 = 54.;

/// How long what was found takes to come, in milliseconds.
const ARRIVE: u64 = 760;

/// Something is being looked for, and this page has what comes of it.
pub struct Looking;

/// An album was found and is on the deck.
pub struct PutOn;

enum State {
    Asking,
    Looking,
    Hits(Vec<Hit>),
    Failed(String),
}

pub struct Search {
    player: Entity<Player>,
    thumbs: Entity<Thumbs>,
    input: Entity<InputState>,
    state: State,
    /// The release that was chosen, while it is fetched.
    fetching: Option<u64>,
    /// Why the last one chosen could not be.
    unfetched: Option<String>,
    scroll: ScrollHandle,
    /// What was found coming up the window.
    arrived: Change,
    looking: Option<Task<()>>,
    _watching: Vec<Subscription>,
}

impl EventEmitter<Looking> for Search {}
impl EventEmitter<PutOn> for Search {}

impl Search {
    pub fn new(
        player: Entity<Player>,
        thumbs: Entity<Thumbs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Artist, album, or a Discogs link"));
        let watching = vec![
            cx.subscribe(&input, |search, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    search.look(cx);
                }
            }),
            cx.observe(&thumbs, |_, _, cx| cx.notify()),
        ];
        Self {
            player,
            thumbs,
            input,
            state: State::Asking,
            fetching: None,
            unfetched: None,
            scroll: ScrollHandle::new(),
            arrived: Change::over(ARRIVE),
            looking: None,
            _watching: watching,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Whether anything has come of it yet, good or bad.
    pub fn has_found(&self) -> bool {
        !matches!(self.state, State::Asking | State::Looking)
    }

    /// How tall this page needs the sheet to be, in a window as tall as this.
    pub fn sheet(&self, window: f32) -> f32 {
        if self.has_found() {
            window - scene::FOUND
        } else {
            scene::ASKING
        }
    }

    /// The field, which is also on the page that the window opens with. It goes from one to
    /// the other, so the window has it and neither page does.
    pub fn field(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let edge = if self.input.focus_handle(cx).is_focused(window) {
            p.accent
        } else {
            p.hairline
        };
        h_flex()
            .h(px(FIELD))
            .pl_4()
            .pr(px(7.))
            .gap_1()
            .rounded(px(FIELD / 2.))
            .bg(if p.night { p.well } else { p.panel })
            .border_1()
            .border_color(edge)
            .shadow(vec![bits::shadow(if p.night { 0.3 } else { 0.1 }, 5., 16.)])
            .child(
                Icon::new(IconName::Search)
                    .size(px(19.))
                    .flex_none()
                    .text_color(p.accent),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.input).appearance(false).cleanable(true)),
            )
            .child(
                Button::new("look")
                    .primary()
                    .child(Icon::new(IconName::ArrowRight).size(px(18.)))
                    .size(px(38.))
                    .rounded(px(19.))
                    .tooltip("Search")
                    .accessibility_label("Search")
                    .on_click(cx.listener(|search, _, window, cx| {
                        search.focus(window, cx);
                        search.look(cx);
                    })),
            )
    }

    pub fn look_for(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        self.look(cx);
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        let Some(wanted) = Wanted::read(&self.input.read(cx).value()) else {
            return;
        };
        (self.state, self.fetching, self.unfetched) = (State::Looking, None, None);
        self.arrived.set_off(cx);
        cx.emit(Looking);
        cx.notify();
        // Replacing the task drops the last search, answered or not.
        self.looking = Some(cx.spawn(async move |search, cx| {
            let found = find(wanted).await;
            let _ = search.update(cx, |search, cx| {
                search.arrived.set_off(cx);
                match found {
                    Ok(Found::Several(hits)) => {
                        search.scroll = ScrollHandle::new();
                        search.state = State::Hits(hits);
                    }
                    Ok(Found::Album(album)) => {
                        search.state = State::Asking;
                        search
                            .player
                            .update(cx, |player, cx| player.put_on(album, cx));
                        cx.emit(PutOn);
                    }
                    Err(fault) => search.state = State::Failed(fault.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn choose(&mut self, id: u64, cx: &mut Context<Self>) {
        (self.fetching, self.unfetched) = (Some(id), None);
        cx.notify();
        self.looking = Some(cx.spawn(async move |search, cx| {
            let found = find(Wanted::Release(id)).await;
            let _ = search.update(cx, |search, cx| {
                search.fetching = None;
                match found {
                    Ok(Found::Album(album)) => {
                        search
                            .player
                            .update(cx, |player, cx| player.put_on(album, cx));
                        cx.emit(PutOn);
                    }
                    Ok(Found::Several(_)) => {}
                    Err(fault) => search.unfetched = Some(fault.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn hit(&self, hit: &Hit, cx: &mut Context<Self>) -> impl IntoElement {
        let p = look::palette(cx);
        let id = hit.id;
        let thumb = hit
            .thumb
            .as_deref()
            .and_then(|url| self.thumbs.update(cx, |thumbs, cx| thumbs.get(url, cx)));
        let blur = settings::get(cx).blur;
        // Discogs writes them as one. The first dash with spaces round it divides them.
        let (artist, title) = hit
            .title
            .split_once(" - ")
            .map_or(("", hit.title.as_str()), |(artist, title)| (artist, title));
        let (artist, title) = (
            SharedString::from(crate::album::artist_name(artist)),
            SharedString::from(title.to_owned()),
        );
        let details = SharedString::from(hit.details());
        let label = format!("{title} by {artist}, {details}");
        let picture = div()
            .size(px(64.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .overflow_hidden()
            .bg(p.well)
            .shadow(vec![bits::shadow(if p.night { 0.4 } else { 0.18 }, 3., 9.)])
            .map(|picture| match thumb {
                Some(thumb) => picture.child(
                    img(if blur { thumb.blurred } else { thumb.sharp })
                        .size_full()
                        .rounded(px(9.))
                        .object_fit(ObjectFit::Cover),
                ),
                None => picture.child(
                    Icon::new(IconName::Disc3)
                        .size(px(28.))
                        .text_color(p.muted.opacity(0.6)),
                ),
            });
        let busy = self.fetching == Some(id);
        h_flex()
            .id(("hit", id))
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .w_full()
            .min_w_0()
            .gap(px(14.))
            .p_2()
            .rounded(px(15.))
            .cursor_pointer()
            .hover(|row| row.bg(p.well.opacity(0.8)))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|row| row.border_color(p.accent))
            .on_click(cx.listener(move |search, _, _, cx| search.choose(id, cx)))
            .child(picture)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_semibold()
                            .truncate()
                            .child(title),
                    )
                    .when(!artist.is_empty(), |text| {
                        text.child(div().text_sm().truncate().child(artist))
                    })
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(p.muted)
                            .child(details),
                    ),
            )
            .when(busy, |row| row.child(Spinner::new().small()))
    }

    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        let middle = || {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .px_10()
                .pb_16()
                .text_center()
        };
        match &self.state {
            State::Asking => {
                let tip = |icon, name, meaning| {
                    h_flex()
                        .w_full()
                        .gap(px(14.))
                        .child(bits::lead(icon, cx))
                        .child(bits::explained(name, meaning, cx))
                };
                bits::on_sheet(scene::ASKING)
                    .gap_5()
                    .pt(px(30.))
                    .child(tip(
                        IconName::Music,
                        "An artist, an album, or both",
                        "A few words will do. They needn’t be the whole name.",
                    ))
                    .child(tip(
                        IconName::Disc3,
                        "Your own pressing",
                        "Paste its Discogs link, or type the number on its page.",
                    ))
                    .into_any_element()
            }
            State::Looking => bits::on_sheet(scene::ASKING)
                .items_center()
                .justify_center()
                .gap_3()
                .pt_0()
                .child(
                    div()
                        .relative()
                        .size(px(record::BUTTON))
                        .child(record::looking(cx)),
                )
                .child(
                    div()
                        .id("looking")
                        .role(Role::Status)
                        .font_semibold()
                        .child("Looking on Discogs…"),
                )
                .into_any_element(),
            State::Hits(hits) if hits.is_empty() => middle()
                .child(
                    Icon::new(IconName::Disc3)
                        .size(px(60.))
                        .text_color(look::palette(cx).strong),
                )
                .child(
                    div()
                        .id("none")
                        .role(Role::Status)
                        .text_lg()
                        .font_semibold()
                        .child("No vinyl by that name on Discogs."),
                )
                .child(bits::note(
                    "Try fewer words, or only the album’s title.",
                    cx,
                ))
                .into_any_element(),
            State::Hits(hits) => {
                let along = self.arrived.along(cx) * ARRIVE as f32;
                let rows = hits
                    .iter()
                    .enumerate()
                    .map(|(row, hit)| {
                        let after = 120. + 40. * row.min(8) as f32;
                        let t = ramp(along, after, after + 300.);
                        div()
                            .relative()
                            .top(px((1. - t) * 18.))
                            .opacity(t)
                            .child(self.hit(hit, cx))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>();
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .id("hits")
                            .role(Role::List)
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(14.))
                            .pb_4()
                            .children(
                                self.unfetched.clone().map(|why| {
                                    div().pb_2().child(bits::trouble("unfetched", why, cx))
                                }),
                            )
                            .children(rows)
                            .child(
                                div()
                                    .px_2()
                                    .pt_3()
                                    .opacity(ramp(along, 400., 700.))
                                    .child(bits::note("Data provided by Discogs.", cx)),
                            ),
                    )
                    .vertical_scrollbar(&self.scroll)
                    .into_any_element()
            }
            State::Failed(why) => v_flex()
                .px_6()
                .pt_2()
                .gap_3()
                .child(bits::trouble("failed", why.clone(), cx))
                .child(
                    Button::new("again")
                        .self_start()
                        .rounded(px(16.))
                        .px_4()
                        .label("Try Again")
                        .on_click(cx.listener(|search, _, _, cx| search.look(cx))),
                )
                .into_any_element(),
        }
    }
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.arrived.is_on(cx) {
            window.request_animation_frame();
        }
        let found = self.has_found();
        // Each hit comes in by itself, and anything else all at once.
        let hits = matches!(&self.state, State::Hits(hits) if !hits.is_empty());
        let come = if hits {
            1.
        } else {
            ramp(self.arrived.along(cx), 0.1, 0.6)
        };
        let results = self.results(cx);
        v_flex()
            .size_full()
            // As far down as the sheet will be. The field is up here.
            .child(div().h(px(scene::FOUND - BAR)).flex_none())
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .opacity(come)
                    .map(|page| {
                        if found {
                            page.rounded_t(px(34.))
                                .overflow_hidden()
                                .pt_4()
                                .child(results)
                        } else {
                            page.justify_end().child(results)
                        }
                    }),
            )
    }
}
