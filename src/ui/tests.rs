//! The whole app, clicked and typed at, against the demo's Discogs and Last.fm.

use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Entity, TestAppContext, Window};

use super::{Page, PlayerWindow};
use crate::demo;
use crate::player::{Account, Mark, Player};
use crate::shell::{self, Shell};
use crate::tray::Choice;

struct Stage<'a> {
    cx: &'a mut TestAppContext,
    shell: Entity<Shell>,
}

impl<'a> Stage<'a> {
    fn new(signed_in: bool, cx: &'a mut TestAppContext) -> Self {
        demo::start();
        if signed_in {
            demo::sign_in();
        }
        let shell = cx.update(|cx| {
            crate::begin(false, cx);
            shell::start(false, cx).expect("the app starts")
        });
        let mut stage = Self { cx, shell };
        stage.settle();
        stage
    }

    /// With the demo's album on the deck.
    fn with_album(cx: &'a mut TestAppContext) -> Self {
        let mut stage = Self::new(true, cx);
        stage.search("marlowe last orders");
        stage.click(("hit", 100_001u64));
        stage
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.cx.executor().advance_clock(Duration::from_millis(400));
        self.cx.run_until_parked();
    }

    /// Lets time go by, in the room and on the record.
    fn pass(&mut self, seconds: u64) {
        demo::pass(Duration::from_secs(seconds));
        self.settle();
    }

    fn window(&mut self) -> (AnyWindowHandle, Entity<PlayerWindow>) {
        self.cx.update(|cx| {
            let (window, view) = self.shell.read(cx).window().expect("the window is open");
            (*window, view.upgrade().expect("the window is open"))
        })
    }

    fn act<T>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> T) -> T {
        let (window, _) = self.window();
        let answer = self.cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx)
        });
        self.settle();
        answer.expect("the window is open")
    }

    fn click(&mut self, id: impl Into<gpui_kit::ElementId>) {
        let id = id.into();
        self.act(|window, cx| window.click(id, cx));
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    fn search(&mut self, text: &str) {
        self.press("cmd-l");
        self.act(|window, cx| {
            window.press("cmd-a", cx);
            window.input(text, cx);
            window.press("enter", cx);
        });
    }

    fn choose(&mut self, choice: Choice) {
        self.shell
            .clone()
            .update(self.cx, |shell, cx| shell.choose(choice, cx));
        self.settle();
    }

    fn page(&mut self) -> Page {
        let (_, view) = self.window();
        view.read_with(self.cx, |view, _| view.page())
    }

    /// To the end of the tracks, where the button for all of them is.
    fn scroll_down(&mut self) {
        let down = gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-2000.));
        self.act(|window, cx| window.scroll("tracks", gpui_kit::ScrollDelta::Pixels(down), cx));
    }

    fn player<T>(&mut self, read: impl FnOnce(&Player) -> T) -> T {
        self.cx
            .update(|cx| read(self.shell.read(cx).player().read(cx)))
    }

    fn is_playing(&mut self) -> bool {
        self.player(|player| player.deck().is_playing())
    }
}

#[gpui_kit::test]
fn a_track_is_scrobbled_once_dated_from_its_start(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    assert_eq!(stage.page(), Page::Player);
    stage.press("space");
    assert!(stage.is_playing());
    let said = demo::calls("track.updateNowPlaying");
    assert_eq!(said.len(), 1);
    assert!(
        said[0].contains("track=Low Tide%2C High Street"),
        "{said:?}"
    );
    // The number that Discogs gives the artist is not part of their name.
    assert!(
        said[0].contains("artist=Marlowe %26 the Night Buses&"),
        "{said:?}"
    );

    // Half of 4:12 is 2:06.
    stage.pass(120);
    assert!(demo::calls("track.scrobble").is_empty());
    stage.pass(10);
    assert_eq!(demo::calls("track.scrobble").len(), 1);
    assert_eq!(
        stage.player(|player| player.mark(0).cloned()),
        Some(Mark::Scrobbled)
    );

    // Version 1 went back to the start when paused, and counted the track again.
    stage.press("space");
    assert!(!stage.is_playing());
    stage.pass(600);
    stage.press("space");
    stage.pass(60);
    assert_eq!(stage.player(|player| player.deck().at()), 0);
    assert_eq!(demo::calls("track.scrobble").len(), 1);

    let sent = demo::calls("track.scrobble").remove(0);
    let sent_at = |form: &str| {
        let (_, rest) = form.split_once("&timestamp[0]=").expect("a time");
        rest.split('&')
            .next()
            .and_then(|time| time.parse::<u64>().ok())
            .expect("a number")
    };
    let now = crate::deck::Now::get().unix;
    // It began 130 + 600 + 60 seconds ago.
    assert!((788..=795).contains(&(now - sent_at(&sent))), "{sent}");
}

#[gpui_kit::test]
fn the_album_plays_through_and_stops(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    // The CD has Chlorine's length, and Last.fm the last two: one with the album, and one
    // only when asked about the track.
    let labels = stage.player(|player| {
        player
            .deck()
            .tracks()
            .iter()
            .map(|t| t.length.label())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        labels,
        [
            "4:12", "3:27", "5:46", "3:34", "6:58", "2:51", "~4:23", "~4:39"
        ]
    );
    stage.click("play");
    for _ in 0..40 {
        stage.pass(60);
    }
    assert!(!stage.is_playing());
    assert_eq!(stage.player(|player| player.deck().at()), 0);
    assert_eq!(demo::calls("track.scrobble").len(), 8);
    assert_eq!(demo::calls("track.updateNowPlaying").len(), 8);
}

#[gpui_kit::test]
fn the_window_opens_ready_to_be_told_what_is_playing(cx: &mut TestAppContext) {
    let mut stage = Stage::new(true, cx);
    // No page to turn to and no field to click first, and a space is only a space.
    stage.act(|window, cx| window.input("marlowe last", cx));
    stage.act(|window, cx| {
        window.press("space", cx);
        window.input("orders", cx);
        window.press("enter", cx);
    });
    assert_eq!(stage.page(), Page::Search);
    stage.click(("hit", 100_001u64));
    assert_eq!(stage.page(), Page::Player);
    // The keys are the player's again.
    stage.press("space");
    assert!(stage.is_playing());

    let mut stage = Stage::new(false, stage.cx);
    stage.click("look");
    assert_eq!(stage.page(), Page::Player, "there is nothing to look for");
    stage.click("start-listen");
    assert_eq!(stage.page(), Page::Listen);
    stage.press("escape");
    stage.click("empty-sign-in");
    assert_eq!(stage.page(), Page::Settings);
}

#[gpui_kit::test]
fn a_picture_that_was_lost_on_the_way_is_asked_for_again(cx: &mut TestAppContext) {
    let mut stage = Stage::new(true, cx);
    let thumb = |stage: &mut Stage| {
        let (_, view) = stage.window();
        let url = "https://demo.invalid/cover/100001";
        let thumbs = view.read_with(stage.cx, |view, _| view.thumbs.clone());
        thumbs.update(stage.cx, |thumbs, cx| thumbs.get(url, cx).is_some())
    };
    // One for each of the hits.
    demo::drop_pictures(6);
    stage.search("marlowe");
    assert!(!thumb(&mut stage), "it was lost");
    stage.cx.executor().advance_clock(Duration::from_secs(1));
    stage.settle();
    assert!(thumb(&mut stage), "it came the second time");
}

#[gpui_kit::test]
fn a_pause_sets_off_nothing_but_what_it_should(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.pass(0);
    stage.cx.executor().advance_clock(Duration::from_secs(2));
    stage.settle();
    let moving = |stage: &mut Stage| {
        let (_, view) = stage.window();
        stage.cx.update(|cx| {
            let view = view.read(cx);
            let others = [
                view.dressed,
                view.came.0,
                view.grown,
                view.arrived,
                view.leaving.1,
            ];
            (
                view.awake.is_on(cx),
                others.iter().any(|change| change.is_on(cx)),
                view.is_moving(cx),
            )
        })
    };
    assert_eq!(moving(&mut stage), (false, false, false));
    // `settle` lets less time go by than it takes to start or to stop.
    stage.click("play");
    assert_eq!(moving(&mut stage), (true, false, true));
    stage.click("play");
    assert_eq!(moving(&mut stage), (true, false, true));
    stage.cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(moving(&mut stage), (false, false, false));
}

#[gpui_kit::test]
fn a_whole_record_is_scrobbled_at_once_if_that_is_meant(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    // The first track has been played and counted, and the second is under way.
    stage.click("play");
    stage.pass(300);
    assert_eq!(demo::calls("track.scrobble").len(), 1);

    stage.scroll_down();
    stage.click("scrobble-all");
    stage.click("scrobble-all-no");
    stage.click("scrobble-all");
    assert_eq!(demo::calls("track.scrobble").len(), 1);
    assert!(stage.is_playing());

    let now = crate::deck::Now::get().unix;
    stage.click("scrobble-all-yes");
    let calls = demo::calls("track.scrobble");
    assert_eq!(calls.len(), 2);
    let times: Vec<u64> = calls[1]
        .split('&')
        .filter(|term| term.starts_with("timestamp["))
        .filter_map(|term| term.split_once('=')?.1.parse().ok())
        .collect();
    let lengths: Vec<u64> = stage.player(|player| {
        let rest = player.deck().tracks().iter().skip(1);
        rest.map(|track| track.length.seconds().into()).collect()
    });
    // The seven that are left, in order, each as the last ends, and the last of them now.
    assert_eq!((times.len(), lengths.len()), (7, 7));
    let ends: Vec<u64> = times
        .iter()
        .zip(&lengths)
        .map(|(began, length)| began + length)
        .collect();
    assert_eq!(ends[..6], times[1..]);
    assert!((now..=now + 2).contains(&ends[6]));

    // Nothing is counted a second time, by the clock or by the button.
    assert!(!stage.is_playing());
    stage.pass(3000);
    assert_eq!(demo::calls("track.scrobble").len(), 2);
    assert_eq!(
        stage.player(|player| (player.left_to_scrobble(), player.unsent())),
        (0, 0)
    );
    assert!(
        (0..8).all(|track| stage.player(|player| player.mark(track) == Some(&Mark::Scrobbled)))
    );
}

#[gpui_kit::test]
fn scrobbling_a_whole_record_needs_an_account_and_waits_for_a_connection(cx: &mut TestAppContext) {
    let mut stage = Stage::new(false, cx);
    stage.search("marlowe");
    stage.click(("hit", 100_001u64));
    stage.scroll_down();
    stage.click("scrobble-all");
    assert_eq!(stage.page(), Page::Settings);

    let mut stage = Stage::with_album(stage.cx);
    stage.scroll_down();
    stage.click("scrobble-all");
    demo::set_offline(true);
    stage.click("scrobble-all-yes");
    assert_eq!(stage.player(Player::unsent), 8);
    demo::set_offline(false);
    stage.cx.executor().advance_clock(Duration::from_secs(61));
    stage.settle();
    assert_eq!(stage.player(Player::unsent), 0);
}

#[gpui_kit::test]
fn playing_needs_an_account_and_looking_does_not(cx: &mut TestAppContext) {
    let mut stage = Stage::new(false, cx);
    stage.search("marlowe");
    stage.click(("hit", 100_001u64));
    assert_eq!(stage.page(), Page::Player);
    stage.click("play");
    assert!(!stage.is_playing());
    assert_eq!(stage.page(), Page::Settings);

    stage.click("sign-in");
    assert!(
        stage.player(|player| matches!(player.account(), Account::Connecting { page: Some(_) }))
    );
    let page = stage.cx.opened_url().expect("a page opens in the browser");
    assert!(
        page.starts_with("https://www.last.fm/api/auth/?") && page.ends_with("token=demo-token"),
        "{page}"
    );
    // The first time it asks, nobody has said yes.
    stage.cx.executor().advance_clock(Duration::from_secs(2));
    stage.settle();
    assert!(!stage.player(Player::is_signed_in));
    stage.cx.executor().advance_clock(Duration::from_secs(2));
    stage.settle();
    assert!(stage.player(Player::is_signed_in));

    stage.press("escape");
    stage.click("play");
    assert!(stage.is_playing());
    stage.choose(Choice::Settings);
    stage.click("sign-out");
    assert!(!stage.is_playing());
    assert!(!stage.player(Player::is_signed_in));
}

#[gpui_kit::test]
fn giving_up_on_signing_in_stops_asking(cx: &mut TestAppContext) {
    let mut stage = Stage::new(false, cx);
    stage.press("cmd-,");
    stage.click("sign-in");
    stage.click("cancel");
    for _ in 0..5 {
        stage.cx.executor().advance_clock(Duration::from_secs(2));
        stage.settle();
    }
    assert!(!stage.player(Player::is_signed_in));
}

#[gpui_kit::test]
fn a_scrobble_waits_for_the_connection(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.click("play");
    demo::set_offline(true);
    stage.pass(130);
    assert_eq!(
        stage.player(|player| (player.mark(0).cloned(), player.unsent())),
        (Some(Mark::Waiting), 1)
    );
    // On to the second track, and past its half.
    stage.pass(122 + 110);
    assert_eq!(
        stage.player(|player| (player.deck().at(), player.unsent())),
        (1, 2)
    );

    demo::set_offline(false);
    stage.cx.executor().advance_clock(Duration::from_secs(61));
    stage.settle();
    assert_eq!(stage.player(Player::unsent), 0);
    assert_eq!(
        stage.player(|player| [0, 1].map(|track| player.mark(track).cloned())),
        [Some(Mark::Scrobbled), Some(Mark::Scrobbled)]
    );
    let last = demo::calls("track.scrobble").pop().expect("a call");
    assert!(
        last.contains("track[0]=Low Tide%2C High Street") && last.contains("track[1]=Number 38"),
        "{last}"
    );
}

#[gpui_kit::test]
fn a_withdrawn_session_says_so_and_loses_nothing(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.click("play");
    demo::withdraw_permission();
    stage.pass(130);
    assert!(stage.player(|player| matches!(player.account(), Account::SignedOut { why: Some(_) })));
    assert!(!stage.is_playing());
    assert_eq!(stage.player(Player::unsent), 1);
}

#[gpui_kit::test]
fn plays_outlast_a_suspended_key(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.click("play");
    demo::suspend_key();
    stage.pass(130);
    // Still signed in, still playing, and the play is kept for an app that is accepted.
    assert!(stage.is_playing() && stage.player(Player::is_signed_in));
    assert_eq!(
        stage.player(|player| (player.mark(0).cloned(), player.unsent())),
        (Some(Mark::Waiting), 1)
    );

    stage.choose(Choice::Settings);
    stage.click("sign-out");
    stage.click("sign-in");
    let why = stage.player(|player| match player.account() {
        Account::SignedOut { why } => why.clone(),
        _ => None,
    });
    assert_eq!(
        why.as_deref(),
        Some("Last.fm didn’t accept this copy of the app. Check for an update.")
    );
}

#[gpui_kit::test]
fn signing_out_leaves_nothing_for_the_next_person(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.click("play");
    demo::set_offline(true);
    stage.pass(130);
    assert_eq!(stage.player(Player::unsent), 1);
    stage.choose(Choice::Settings);
    stage.click("sign-out");
    assert_eq!(
        stage.player(|player| (player.unsent(), player.mark(0).cloned())),
        (0, None)
    );
}

#[gpui_kit::test]
fn a_link_puts_its_release_on_and_a_bad_number_says_why(cx: &mut TestAppContext) {
    let mut stage = Stage::new(true, cx);
    stage.search("https://www.discogs.com/release/100001-Marlowe-Last-Orders");
    assert_eq!(stage.page(), Page::Player);
    assert_eq!(
        stage.player(|player| player.album().map(|album| album.id)),
        Some(100_001)
    );
    stage.search("r999");
    assert_eq!(stage.page(), Page::Search);
    stage.act(|window, _| assert!(window.try_find("again").is_some()));
    // The record that was on stays on.
    assert!(stage.player(|player| player.album().is_some()));
}

#[gpui_kit::test]
fn what_is_heard_is_looked_for(cx: &mut TestAppContext) {
    let mut stage = Stage::new(true, cx);
    stage.click("listen");
    assert_eq!(stage.page(), Page::Listen);
    // Apple's terms for Shazam ask for this.
    stage.click("apple-music");
    let page = stage.cx.opened_url();
    assert_eq!(page.as_deref(), Some("https://music.apple.com/demo"));
    stage.click("look-for");
    assert_eq!(stage.page(), Page::Search);
    stage.click(("hit", 100_001u64));
    assert_eq!(
        stage
            .player(|player| player.album().map(|album| album.title.clone()))
            .as_deref(),
        Some("Last Orders at the Lido")
    );
}

#[gpui_kit::test]
fn a_space_in_a_search_does_not_start_the_record(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.press("cmd-l");
    stage.press("space");
    assert!(!stage.is_playing());
    assert_eq!(stage.page(), Page::Search);
    stage.press("escape");
    assert_eq!(stage.page(), Page::Player);
    stage.press("cmd-right");
    assert_eq!(stage.player(|player| player.deck().at()), 1);
}

#[gpui_kit::test]
fn the_record_plays_on_with_the_window_closed(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    stage.click("play");
    stage.press("cmd-w");
    stage
        .cx
        .update(|cx| assert!(stage.shell.read(cx).window().is_none()));
    stage.pass(130);
    assert_eq!(demo::calls("track.scrobble").len(), 1);
    stage.choose(Choice::Window);
    assert_eq!(stage.page(), Page::Player);
    assert!(stage.is_playing());
}

#[gpui_kit::test]
fn everything_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let mut stage = Stage::with_album(cx);
    let (window, _) = stage.window();
    let (width, height) = shell::SMALLEST;
    stage.cx.simulate_window_resize(
        window,
        gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)),
    );
    stage.settle();
    stage.act(|window, _| {
        for id in ["previous", "play", "next"] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.bottom() < gpui_kit::px(height - 100.),
                "{id}: {bounds:?}"
            );
        }
        let row = window.find(("track", 0usize)).bounds();
        assert!(
            row.left() >= gpui_kit::px(0.)
                && row.right() <= gpui_kit::px(width)
                && row.bottom() < gpui_kit::px(height),
            "{row:?}"
        );
    });
}
