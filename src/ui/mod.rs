//! What is in the window: the player, and the pages that take its place for a moment.

mod about;
mod bits;
mod hood;
mod levels;
mod listen;
pub mod look;
mod motion;
mod player;
mod record;
mod scene;
mod search;
mod settings;
mod start;
#[cfg(test)]
mod tests;
mod waveform;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{Icon, StyledExt as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Context, Entity, FocusHandle, KeyBinding, Role,
    ScrollHandle, Subscription, Task, Window, actions, div, linear_color_stop, linear_gradient, px,
};

use crate::artwork::{Colours, Sleeve, Thumbs};
use crate::player::{Mark, Player};
use motion::{Change, Glide, ramp};

actions!(vinyl_window, [Back]);

/// How tall the bar along the top is. The traffic lights sit in the middle of it.
const BAR: f32 = 48.;
/// The gap between the bar and the record.
const ABOVE: f32 = 14.;

pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Back, Some("Page"))]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Player,
    Search,
    Listen,
    Settings,
    About,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Player => "Vinyl Scrobbler",
            Self::Search => "Find an Album",
            Self::Listen => "Listen",
            Self::Settings => "Settings",
            Self::About => "About",
        }
    }
}

/// What can be under the bar. The player is two of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Start,
    Deck,
    Search,
    Listen,
    Settings,
    About,
}

/// How long a page takes to go, and the next one to come, in milliseconds.
const LEAVE: u64 = 130;
const ARRIVE: u64 = 900;

pub struct PlayerWindow {
    player: Entity<Player>,
    page: Page,
    /// The last page to have a hood, how deep that is, and how tall the window was then.
    hooded: View,
    deep: Glide,
    tall: f32,
    /// The colours of the hood and what is under it, the ones before, and how far the hood of
    /// the one has come down over the other.
    under: Option<Colours>,
    under_was: Option<Colours>,
    poured: Glide,
    /// What is in front of the hood where a record is chosen.
    scene: scene::Scene,
    /// The page on show, how far it has come, and the one that is on its way out.
    view: View,
    arrived: Change,
    leaving: (View, Change),
    /// Whether that is the one being drawn.
    is_last: bool,
    recolouring: Option<Task<()>>,
    search: Entity<search::Search>,
    listen: Entity<listen::Listen>,
    thumbs: Entity<Thumbs>,
    spin: record::Spin,
    /// Where GPUI's own clock for turning things was at one moment, in turns of the record.
    clock: Rc<Cell<Option<(Instant, f32)>>>,
    /// 1 while the record plays, and 0 when it doesn't, by way of everything between.
    awake: Glide,
    /// The change from playing to not, or back, as the icon shows it.
    pressed: Change,
    /// The sleeve on show and the one before it.
    sleeve: Option<Sleeve>,
    sleeve_was: Option<Sleeve>,
    dressed: Change,
    /// The record and the track last seen on the deck.
    on: (u64, usize),
    /// The track coming on, and which way it came: 1 for forwards.
    came: (Change, f32),
    /// Its waveform growing.
    grown: Change,
    /// Each track's mark, as it arrives.
    marks: Vec<(Option<Mark>, Change)>,
    /// Whether to scrobble the whole record is being asked.
    asking: bool,
    tracks: ScrollHandle,
    page_scroll: ScrollHandle,
    focus: FocusHandle,
    _watching: Vec<Subscription>,
}

impl PlayerWindow {
    pub fn new(
        player: Entity<Player>,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let thumbs = cx.new(|_| Thumbs::default());
        let search = cx.new(|cx| search::Search::new(player.clone(), thumbs.clone(), window, cx));
        let listen = cx.new(|_| listen::Listen::new());
        let watching = vec![
            cx.observe(&player, Self::player_changed),
            cx.observe(&thumbs, |_, _, cx| cx.notify()),
            cx.observe(&search, |this, _, cx| {
                this.follow_page(cx);
                cx.notify();
            }),
            cx.observe(&listen, |this, _, cx| {
                this.follow_page(cx);
                cx.notify();
            }),
            cx.subscribe_in(&search, window, |this, _, search::Looking, window, cx| {
                this.go(Page::Search, window, cx)
            }),
            cx.subscribe_in(&search, window, |this, _, search::PutOn, window, cx| {
                this.go(Page::Player, window, cx)
            }),
            cx.subscribe_in(
                &listen,
                window,
                |this, _, listen::LookFor(text), window, cx| {
                    this.search
                        .update(cx, |search, cx| search.look_for(text, window, cx));
                    this.go(Page::Search, window, cx);
                },
            ),
            window.observe_window_appearance(|_, cx| look::apply(cx)),
        ];
        let (spin, on, sleeve, marks) = {
            let player = player.read(cx);
            let deck = player.deck();
            (
                record::Spin::new(deck.is_playing()),
                (player.record(), deck.at()),
                player.sleeve().cloned(),
                // These were here before the window was.
                (0..deck.tracks().len())
                    .map(|track| (player.mark(track).cloned(), Change::over(300)))
                    .collect(),
            )
        };
        let under = sleeve.as_ref().and_then(|sleeve| sleeve.colours);
        look::start(under, cx);
        let mut this = Self {
            awake: Glide::at(if spin.playing { 1. } else { 0. }, Change::over(800)),
            pressed: Change::over(420),
            spin,
            clock: Rc::default(),
            sleeve,
            sleeve_was: None,
            dressed: Change::over(800),
            on,
            came: (Change::over(520), 1.),
            grown: Change::over(1100),
            marks,
            asking: false,
            player,
            page: Page::Player,
            hooded: View::Deck,
            deep: Glide::at(0., Change::over(800)),
            tall: 0.,
            under,
            under_was: under,
            poured: Glide::at(1., Change::over(1100)),
            scene: scene::Scene::new(),
            view: View::Deck,
            arrived: Change::over(ARRIVE),
            leaving: (View::Deck, Change::over(LEAVE)),
            is_last: false,
            recolouring: None,
            search,
            listen,
            thumbs,
            tracks: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _watching: watching,
        };
        this.focus.focus(window, cx);
        this.go(page, window, cx);
        // The window opens on its page, and not on its way there.
        (this.arrived, this.leaving.1) = (Change::over(ARRIVE), Change::over(LEAVE));
        this.recolouring = None;
        this.recolour(cx);
        this.scene.open();
        this
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Takes note of the marks, and sets off any that are new one after another.
    fn follow_marks(&mut self, cx: &App) {
        let marks: Vec<_> = {
            let player = self.player.read(cx);
            let tracks = 0..player.deck().tracks().len();
            tracks.map(|track| player.mark(track).cloned()).collect()
        };
        self.marks.resize(marks.len(), (None, Change::over(300)));
        let mut wait = Duration::ZERO;
        for (known, mark) in self.marks.iter_mut().zip(marks) {
            if known.0 != mark {
                known.0 = mark;
                known.1.set_off_after(wait, cx);
                wait += Duration::from_millis(60);
            }
        }
    }

    /// Whether anything is on its way, and there has to be another frame.
    fn is_moving(&self, cx: &App) -> bool {
        let changes = [
            self.pressed,
            self.dressed,
            self.came.0,
            self.grown,
            self.arrived,
            self.leaving.1,
        ];
        let marks = self.marks.iter().map(|(_, change)| *change);
        self.spin.is_changing(cx)
            || self.awake.is_on(cx)
            || self.scene.is_moving(cx)
            || self.deep.is_on(cx)
            || self.poured.is_on(cx)
            || changes
                .into_iter()
                .chain(marks)
                .any(|change| change.is_on(cx))
    }

    /// Sets off whatever has changed since the player was last looked at.
    fn player_changed(&mut self, player: Entity<Player>, cx: &mut Context<Self>) {
        let (playing, on, sleeve) = {
            let player = player.read(cx);
            (
                player.deck().is_playing(),
                (player.record(), player.deck().at()),
                player.sleeve().cloned(),
            )
        };
        if self.spin.playing != playing {
            let now = cx.background_executor().now();
            let steady = self.clock.get().map_or(0., |(at, turns)| {
                turns + record::turns(now.saturating_duration_since(at))
            });
            self.spin.set(playing, now, steady);
            self.awake.go(if playing { 1. } else { 0. }, cx);
            self.pressed.set_off(cx);
        }
        if self.on != on {
            let forwards = on.0 != self.on.0 || on.1 > self.on.1;
            self.came.1 = if forwards { 1. } else { -1. };
            self.came.0.set_off(cx);
            self.grown.set_off(cx);
            self.asking &= on.0 == self.on.0;
            self.on = on;
            // Not away from what is being asked, which is at the end of the list.
            if !self.asking {
                self.tracks
                    .scroll_to_item(player::row_of(player.read(cx).deck().tracks(), on.1));
            }
        }
        let picture = |sleeve: &Option<Sleeve>| sleeve.as_ref().map(|s| Arc::as_ptr(&s.sharp));
        if picture(&self.sleeve) != picture(&sleeve) {
            let old = std::mem::replace(&mut self.sleeve, sleeve.clone());
            // The one before that is off the screen by now.
            if let Some(gone) = std::mem::replace(&mut self.sleeve_was, old) {
                for picture in [gone.sharp, gone.blurred] {
                    cx.drop_image(picture, None);
                }
            }
            self.dressed.set_off(cx);
        }
        self.follow_marks(cx);
        self.follow_page(cx);
        cx.notify();
    }

    /// Whether this is the player, with no record on.
    fn is_waiting(&self, cx: &App) -> bool {
        self.page == Page::Player && self.player.read(cx).deck().track().is_none()
    }

    /// Whether this is one of the pages for choosing a record, which have no hood.
    fn is_choosing(&self, cx: &App) -> bool {
        matches!(self.page, Page::Search | Page::Listen) || self.is_waiting(cx)
    }

    /// What is under the bar on this page.
    fn view_now(&self, cx: &App) -> View {
        match self.page {
            Page::Player if self.is_waiting(cx) => View::Start,
            Page::Player => View::Deck,
            Page::Search => View::Search,
            Page::Listen => View::Listen,
            Page::Settings => View::Settings,
            Page::About => View::About,
        }
    }

    /// Sends the hood, the scene and the colours to where they should be on this page.
    fn follow_page(&mut self, cx: &mut Context<Self>) {
        let (view, choosing) = (self.view_now(cx), self.is_choosing(cx));
        let turned = self.view != view;
        if turned {
            self.leaving.0 = std::mem::replace(&mut self.view, view);
            self.leaving.1.set_off(cx);
            self.arrived.set_off(cx);
        }
        // Behind the scene the hood stays as it was.
        if !choosing {
            self.hooded = view;
            let covered = self.scene.is_all(cx);
            // The last record's colours stay until there are some to take their place, unless
            // nobody can see them.
            let waiting = self.player.read(cx).is_looking_for_sleeve();
            let colours = self.sleeve.as_ref().and_then(|sleeve| sleeve.colours);
            if covered {
                (self.under, self.under_was) = (colours, colours);
                self.poured.put(1.);
                self.deep.put(0.);
            } else if !waiting && self.under != colours {
                self.under_was = std::mem::replace(&mut self.under, colours);
                self.poured.put(0.);
                self.poured.go(1., cx);
            }
        }
        let (search, listen) = (self.search.read(cx), self.listen.read(cx));
        let cue = scene::Cue {
            shown: choosing,
            start: self.start_sheet(cx),
            listen: listen.sheet(),
            listening: self.page == Page::Listen,
            ripple: self.page == Page::Listen && listen.is_listening(),
            heard: listen.has_heard(),
            finding: self.page == Page::Search,
            found: search.has_found(),
            field: matches!(view, View::Start | View::Search),
        };
        self.scene.go(cue, cx);
        // Not while the last page can still be seen, which is in the last colours.
        if self.leaving.1.is_on(cx) {
            if turned {
                self.recolouring = Some(cx.spawn(async move |this, cx| {
                    let gone = Duration::from_millis(LEAVE);
                    cx.background_executor().timer(gone).await;
                    let _ = this.update(cx, |this, cx| this.recolour(cx));
                }));
            }
        } else {
            self.recolour(cx);
        }
    }

    /// Has everything take the colours of this page: the sleeve's, or the app's own where a
    /// record is chosen.
    fn recolour(&mut self, cx: &mut Context<Self>) {
        let colours = self.under.filter(|_| !self.is_choosing(cx));
        look::follow(colours, cx);
    }

    /// How far part of a page has come: how much of it there is to see, and how far down it
    /// still is. The parts come one after another, once the scene has made room for them.
    fn enter(&self, part: usize, cx: &App) -> (f32, f32) {
        if self.is_last {
            return (1., 0.);
        }
        let had_scene = matches!(self.leaving.0, View::Start | View::Search | View::Listen);
        // Where it goes, there is something of the page's own to see once it has.
        let wait = if had_scene && !self.is_choosing(cx) {
            260.
        } else {
            90.
        };
        let gone = self.arrived.along(cx) * ARRIVE as f32;
        let after = wait + 55. * part as f32;
        let t = ramp(gone, after, after + 300.);
        (t, (1. - t) * 14.)
    }

    /// How far a page's things are from where they will be, on a sheet that is still on its way
    /// to being as tall as they need.
    fn ride(&self, tall: f32, window: f32, cx: &App) -> f32 {
        tall - self.scene.sheet(self.hero_sheet(window), window, cx)
    }

    /// How tall the sheet with the tracks on it is.
    fn tracks_sheet(&self, window: f32) -> f32 {
        window - BAR - ABOVE - record::cover_in(window) - player::UNDER_COVER
    }

    fn hero_sheet(&self, window: f32) -> f32 {
        match self.hooded {
            View::Deck => self.tracks_sheet(window),
            _ => -40.,
        }
    }

    /// What the scene's picture goes into on the page that has a hood, or last had one.
    fn hero(&self, window: &Window, cx: &App) -> scene::Hero {
        let (width, height): (f32, f32) = {
            let size = window.viewport_size();
            (size.width.into(), size.height.into())
        };
        let square = |side: f32, top: f32, round: f32| scene::Frame {
            left: (width - side) / 2.,
            top,
            width: side,
            height: side,
            round,
        };
        let room = record::cover_in(height);
        let frame = match self.hooded {
            View::Settings => {
                let side = settings::PORTRAIT;
                square(side, BAR + settings::ABOVE, side / 2.)
            }
            // It has nothing there but the hood.
            View::About => scene::Frame {
                left: 0.,
                top: 0.,
                width,
                height: about::HOOD,
                round: hood::ROUND,
            },
            _ => {
                let side = record::side(room, self.awake.value(cx));
                square(side, BAR + ABOVE + (room - side) / 2., record::CORNER)
            }
        };
        let deck = self.hooded == View::Deck;
        let blur = crate::settings::get(cx).blur;
        let front = self.sleeve.as_ref().filter(|_| deck).map(|sleeve| {
            let picture = if blur { &sleeve.blurred } else { &sleeve.sharp };
            (picture.clone().into(), self.dressed.eased(cx))
        });
        scene::Hero {
            frame,
            sheet: self.hero_sheet(height),
            under: look::of(self.under, cx),
            front,
            stays: deck,
        }
    }

    /// A page, as far as it has come or gone.
    fn page_in(
        &mut self,
        view: View,
        seen: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tall: f32 = window.viewport_size().height.into();
        let sheet = match view {
            View::Start => Some(self.start_sheet(cx)),
            View::Search => Some(self.search.read(cx).sheet(tall)),
            View::Listen => Some(self.listen.read(cx).sheet()),
            _ => None,
        };
        let ride = sheet.map(|sheet| self.ride(sheet, tall, cx));
        let page = match view {
            View::Start => self.start(cx).into_any_element(),
            View::Deck => self.deck(window, cx),
            View::Search => self.search.clone().into_any_element(),
            View::Listen => self.listen.clone().into_any_element(),
            View::Settings => self.settings(cx).into_any_element(),
            View::About => self.about(cx).into_any_element(),
        };
        let (come, down) = match view {
            // Its parts come by themselves.
            View::Deck => (1., 0.),
            _ => self.enter(0, cx),
        };
        div()
            .absolute()
            .left_0()
            .top(px(ride.unwrap_or(down)))
            .size_full()
            .opacity(come * seen)
            .child(page)
            .into_any_element()
    }

    /// Turns to a page. Listening starts when its page is shown and stops when it is left.
    pub fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.page, page);
        if was != page {
            self.asking = false;
            self.page_scroll = ScrollHandle::new();
        }
        if was == Page::Listen && page != Page::Listen {
            self.listen.update(cx, |listen, cx| listen.stop(cx));
        }
        match page {
            Page::Search => self
                .search
                .update(cx, |search, cx| search.focus(window, cx)),
            Page::Listen if was != Page::Listen => {
                self.focus.focus(window, cx);
                self.listen.update(cx, |listen, cx| listen.start(cx));
            }
            Page::Settings => {
                self.focus.focus(window, cx);
                self.player
                    .update(cx, |player, cx| player.refresh_profile(cx));
            }
            // Somebody without a record on is about to say which.
            Page::Player if self.is_waiting(cx) => self
                .search
                .update(cx, |search, cx| search.focus(window, cx)),
            _ => self.focus.focus(window, cx),
        }
        self.follow_page(cx);
        cx.notify();
    }

    /// What the player is doing, over the record.
    fn heading(&self, cx: &App) -> &'static str {
        let deck = self.player.read(cx).deck();
        match deck.track() {
            None => "Vinyl Scrobbler",
            Some(_) if deck.is_playing() => "Now Playing",
            Some(_) if deck.is_under_way() => "Paused",
            Some(_) => "Ready to Play",
        }
    }

    /// The bar along the top, which also moves the window.
    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = if self.is_choosing(cx) {
            look::of(None, cx).ink
        } else {
            look::of(self.under, cx).on_hood
        };
        let come = ramp(self.arrived.along(cx) * ARRIVE as f32, 40., 260.);
        let on_hood = ButtonCustomVariant::new(cx)
            .foreground(ink)
            .hover(ink.opacity(0.14))
            .active(ink.opacity(0.24));
        let go =
            |id: &'static str, icon, page, label: &'static str, keys, cx: &mut Context<Self>| {
                Button::new(id)
                    .custom(on_hood)
                    .size(px(32.))
                    .rounded(px(10.))
                    // Larger than the Kit would have an icon.
                    .child(Icon::new(icon).size(px(18.)))
                    .tooltip(format!("{label}  {keys}"))
                    .accessibility_label(label)
                    .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
            };
        let bar = TitleBar::new()
            .h(px(BAR))
            .border_b_0()
            .bg(gpui_kit::transparent_black())
            .pr(px(10.));
        let (id, text) = match self.page {
            Page::Player => ("heading", self.heading(cx)),
            page => ("page-title", page.title()),
        };
        let heading = div()
            .id(id)
            .role(Role::Heading)
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(BAR))
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .font_semibold()
            .text_color(ink)
            .opacity(come)
            .child(text);
        let bar = if self.page == Page::Player {
            bar.child(div()).child(
                h_flex()
                    .gap_1()
                    .opacity(come)
                    .child(go(
                        "find",
                        IconName::Search,
                        Page::Search,
                        "Find an album",
                        "⌘L",
                        cx,
                    ))
                    .child(go(
                        "listen",
                        IconName::Mic,
                        Page::Listen,
                        "Listen for a record",
                        "⇧⌘L",
                        cx,
                    ))
                    .child(go(
                        "settings",
                        IconName::Settings,
                        Page::Settings,
                        "Settings",
                        "⌘,",
                        cx,
                    )),
            )
        } else {
            let back = go(
                "back",
                IconName::ChevronLeft,
                Page::Player,
                "Back to the player",
                "esc",
                cx,
            );
            bar.child(div().opacity(come).child(back)).child(div())
        };
        div().relative().w_full().child(heading).child(bar)
    }

    /// Finds out where GPUI's clock is, which it tells only to an animation that keeps time
    /// with it. This one is not to be seen, and is gone once it has answered.
    fn set_clock(&self, cx: &App) -> impl IntoElement {
        let (clock, now) = (self.clock.clone(), cx.background_executor().now());
        let time = Animation::new(record::TURN)
            .repeat_synced()
            .with_max_fps(1.);
        div()
            .absolute()
            .with_animation("clock", time, move |nothing, turns| {
                clock.set(Some((now, turns)));
                nothing
            })
    }

    /// How deep the hood is on the page that has it.
    fn hood_on(&self, window: f32) -> f32 {
        match self.hooded {
            View::Settings => settings::HOOD,
            View::About => about::HOOD,
            _ => BAR + ABOVE + record::cover_in(window) * 0.6,
        }
    }

    /// The block of the sleeve's colour at the top of the window, with the scene in front of
    /// it. The cover hangs over the edge, and so does what other pages have in its place.
    fn hood(&self, window: &Window, cx: &App) -> impl IntoElement {
        let deep = self.deep.value(cx);
        let ground = |p: look::Palette| {
            div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(p.crest, 0.15),
                linear_color_stop(p.ground, 0.8),
            ))
        };
        let (p, was) = (look::of(self.under, cx), look::of(self.under_was, cx));
        // One record's colour comes down over the last one's. Mixed, they would go muddy.
        let t = self.poured.value(cx);
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .when(t < 1., |whole| whole.child(ground(was)))
            .child(ground(p).opacity(t))
            .when(t < 1., |whole| whole.child(hood::draw(was, deep)))
            .child(hood::draw(p, deep * t))
            .children(self.scene.draw(self.hero(window, cx), window, cx))
    }

    /// The field that is on two pages, on its way from one to the other or on either.
    fn field(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tall: f32 = window.viewport_size().height.into();
        let (top, seen) = self.scene.field(self.hero_sheet(tall), tall, cx)?;
        // It waits its turn, unless it was already there.
        let had_one = matches!(self.leaving.0, View::Start | View::Search);
        let seen = seen * if had_one { 1. } else { self.enter(0, cx).0 };
        let field = self
            .search
            .update(cx, |search, cx| search.field(window, cx).into_any_element());
        let place = div()
            .absolute()
            .left_0()
            .top(px(top))
            .w_full()
            .px(px(bits::EDGE))
            .opacity(seen)
            .child(field);
        Some(place.into_any_element())
    }
}

impl Render for PlayerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tall: f32 = window.viewport_size().height.into();
        let deep = self.hood_on(tall);
        // The hood goes with the window's edge when that is what moved.
        if self.tall != tall {
            self.tall = tall;
            self.deep.put(deep);
        } else if !self.is_choosing(cx) {
            self.deep.go(deep, cx);
        }
        if self.is_moving(cx) {
            window.request_animation_frame();
        }
        let p = look::palette(cx);
        let (gone, going) = self.leaving;
        let last = going.is_on(cx).then(|| {
            // The player's go sooner, from under the picture as it grows.
            let quick = gone == View::Deck && self.is_choosing(cx);
            let seen = 1. - ramp(going.along(cx), 0., if quick { 0.6 } else { 1. });
            self.is_last = true;
            let page = self.page_in(gone, seen, window, cx);
            self.is_last = false;
            div()
                .absolute()
                .inset_0()
                .child(page)
                // It has gone as far as clicking is concerned.
                .child(div().absolute().inset_0().occlude())
        });
        let page = self.page_in(self.view, 1., window, cx);
        div()
            .id("window")
            // Without a record there is nothing for the player's keys to do, and a space is
            // for typing.
            .key_context(if self.page == Page::Player && !self.is_waiting(cx) {
                "Player"
            } else {
                "Page"
            })
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Back, window, cx| this.go(Page::Player, window, cx)))
            .relative()
            .size_full()
            .bg(p.ground)
            .text_color(p.ink)
            .child(self.hood(window, cx))
            .children(self.clock.get().is_none().then(|| self.set_clock(cx)))
            .child(
                v_flex().size_full().child(self.bar(cx)).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .children(last)
                        .child(page),
                ),
            )
            .children(self.field(window, cx))
    }
}
