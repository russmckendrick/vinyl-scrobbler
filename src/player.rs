//! What the app is doing: the album on the deck, the Last.fm account, and the plays on
//! their way there. The window and the menu bar icon both show this and neither owns it, so
//! a record plays on with the window closed.

use std::collections::HashMap;
use std::time::Duration;

use futures::FutureExt as _;
use gpui_kit::{App, AsyncApp, Context, EventEmitter, SystemNotification, Task, WeakEntity};
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

use crate::album::{Album, Length, Track};
use crate::artwork::{self, SHARP, SLEEVE, Sleeve};
use crate::deck::{Deck, Happening, Now, scrobble_point};
use crate::lastfm::{self, AlbumInfo, Fault, Play, Profile, TrackInfo};
use crate::settings::{self, session};
use crate::{apple, discogs};

/// How often the deck is told the time. The clock on screen shows whole seconds.
const TICK: Duration = Duration::from_millis(250);
/// How often to ask whether the person has allowed the app, and for how long.
const ASK_AGAIN: Duration = Duration::from_secs(2);
const PATIENCE: u32 = 300;
/// How long to leave Last.fm alone when it could not be reached.
const RETRY: Duration = Duration::from_secs(60);

pub enum Account {
    SignedOut {
        /// Why, if it was not the person's doing.
        why: Option<String>,
    },
    /// Waiting for the person to allow the app on this page.
    Connecting { page: Option<String> },
    SignedIn {
        session: String,
        profile: Option<Profile>,
    },
}

/// What became of a track's play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Sent, or waiting for a connection to send it over.
    Waiting,
    Scrobbled,
    Refused,
}

/// A play Last.fm has yet to take.
struct Unsent {
    play: Play,
    /// Its row in the track list, and the loading of the album it belongs to.
    row: Option<(u64, usize)>,
}

pub enum PlayerEvent {
    /// Playing needs a Last.fm account, and there isn't one.
    NeedsAccount,
}

pub struct Player {
    deck: Deck,
    album: Option<Album>,
    sleeve: Option<Sleeve>,
    account: Account,
    marks: HashMap<usize, Mark>,
    unsent: Vec<Unsent>,
    /// Goes up with each album put on, so that late news of the last one is ignored.
    loading: u64,
    /// Whether the album's artwork is still being looked for.
    looking: bool,
    sending: bool,
    /// Goes up when the waiting plays are thrown away, so that word of any that were on
    /// their way at the time is ignored.
    outbox: u64,
    ticking: Option<Task<()>>,
    awake: Option<Awake>,
    signing_in: Option<Task<()>>,
    retrying: Option<Task<()>>,
}

impl EventEmitter<PlayerEvent> for Player {}

impl Player {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let unsent = settings::unsent(cx)
            .into_iter()
            .map(|play| Unsent { play, row: None })
            .collect();
        let mut player = Self {
            deck: Deck::default(),
            album: None,
            sleeve: None,
            account: Account::SignedOut { why: None },
            marks: HashMap::new(),
            unsent,
            loading: 0,
            looking: false,
            sending: false,
            outbox: 0,
            ticking: None,
            awake: None,
            signing_in: None,
            retrying: None,
        };
        if let Some(session) = session::load(cx) {
            player.signed_in(session, cx);
        }
        player
    }

    pub fn deck(&self) -> &Deck {
        &self.deck
    }

    pub fn album(&self) -> Option<&Album> {
        self.album.as_ref()
    }

    pub fn sleeve(&self) -> Option<&Sleeve> {
        self.sleeve.as_ref()
    }

    /// Whether there may yet be a sleeve.
    pub fn is_looking_for_sleeve(&self) -> bool {
        self.looking
    }

    /// Which record this is, counting from the first put on.
    pub fn record(&self) -> u64 {
        self.loading
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn mark(&self, track: usize) -> Option<&Mark> {
        self.marks.get(&track)
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self.account, Account::SignedIn { .. })
    }

    // The record.

    /// Puts an album on, stopped at its first track, and looks for what Discogs lacks.
    pub fn put_on(&mut self, album: Album, cx: &mut Context<Self>) {
        self.stop(cx);
        self.loading += 1;
        self.marks.clear();
        self.sleeve = None;
        self.looking = true;
        self.deck = Deck::new(album.tracks.clone());

        let (loading, artist, title, cover, master) = (
            self.loading,
            album.artist.clone(),
            album.title.clone(),
            album.cover.clone(),
            album.master,
        );
        self.album = Some(album);
        cx.notify();

        // One question to Last.fm answers both what the sleeve looks like and, if Discogs
        // can't say, how long the tracks are.
        let info = {
            let (artist, title) = (artist.clone(), title.clone());
            async move { lastfm::album(&artist, &title).await.unwrap_or_default() }
                .boxed_local()
                .shared()
        };
        let lengths = info.clone();
        cx.spawn(async move |player, cx| find_lengths(&player, loading, master, lengths, cx).await)
            .detach();
        cx.spawn(async move |player, cx| {
            // Apple Music has the best pictures, then Last.fm, whose are often small.
            // Discogs always has something. The first that is sharp will do.
            let mut best = match apple::artwork(&artist, &title, SLEEVE as i32).await {
                Ok(url) => artwork::sleeve(&url, cx).await,
                Err(fault) => {
                    tracing::debug!("no artwork from Apple Music: {fault}");
                    None
                }
            };
            for url in [info.await.picture, cover].into_iter().flatten() {
                let edge = best.as_ref().map_or(0, |sleeve| sleeve.edge);
                if edge < SHARP
                    && let Some(sleeve) = artwork::sleeve(&url, cx).await
                    && sleeve.edge > edge
                {
                    best = Some(sleeve);
                }
            }
            player.update(cx, |player, cx| {
                if player.loading == loading {
                    player.sleeve = best;
                    player.looking = false;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    /// The tracks nobody has given a length to yet. `None` if there are none, or if this is
    /// no longer the album that is on.
    fn lacking(&self, loading: u64) -> Option<Vec<(usize, Track)>> {
        let album = self.album.as_ref().filter(|_| self.loading == loading)?;
        let tracks = album.tracks.iter().cloned().enumerate();
        let lacking: Vec<_> = tracks
            .filter(|(_, track)| track.length == Length::Assumed)
            .collect();
        (!lacking.is_empty()).then_some(lacking)
    }

    fn learn(&mut self, loading: u64, learn: impl FnOnce(&mut Album), cx: &mut Context<Self>) {
        if let Some(album) = self.album.as_mut().filter(|_| self.loading == loading) {
            learn(album);
            self.deck.relabel(album.tracks.clone());
            cx.notify();
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.deck.is_playing() {
            self.stop(cx);
        } else if self.may_play(cx) {
            let news = self.deck.play(Now::get());
            self.act_on(news, cx);
        }
    }

    pub fn play_from(&mut self, track: usize, cx: &mut Context<Self>) {
        if self.may_play(cx) {
            let news = self.deck.play_from(track, Now::get());
            self.act_on(news, cx);
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        if self.deck.has_next() {
            self.skip_to(self.deck.at() + 1, cx);
        }
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        if self.deck.has_previous() {
            self.skip_to(self.deck.at() - 1, cx);
        }
    }

    fn skip_to(&mut self, track: usize, cx: &mut Context<Self>) {
        let news = self.deck.skip_to(track, Now::get());
        self.act_on(news, cx);
    }

    /// Whether there is somebody to scrobble for. Asks them to sign in if not.
    pub fn may_play(&self, cx: &mut Context<Self>) -> bool {
        if !self.is_signed_in() {
            cx.emit(PlayerEvent::NeedsAccount);
        }
        self.is_signed_in()
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.deck.pause(Now::get());
        self.keep_time(cx);
        cx.notify();
    }

    /// Tells the deck the time.
    pub fn tick(&mut self, now: Now, cx: &mut Context<Self>) {
        let news = self.deck.tick(now);
        self.act_on(news, cx);
    }

    fn act_on(&mut self, news: Vec<Happening>, cx: &mut Context<Self>) {
        for happening in news {
            match happening {
                Happening::NowPlaying(track) => {
                    // Only a fresh start: a track picked up again keeps its mark.
                    if self.deck.at() == track
                        && self.deck.elapsed(Now::get().instant) < Duration::from_secs(1)
                    {
                        self.marks.remove(&track);
                    }
                    self.say_now_playing(track, cx);
                }
                Happening::Counted { track, began } => {
                    if let Some(play) = self.play_of(track, began) {
                        self.marks.insert(track, Mark::Waiting);
                        self.unsent.push(Unsent {
                            play,
                            row: Some((self.loading, track)),
                        });
                        self.keep_unsent(cx);
                        self.send(cx);
                    }
                }
                Happening::Finished => tracing::debug!("the album has finished"),
            }
        }
        self.keep_time(cx);
        cx.notify();
    }

    /// Runs the clock, and asks macOS not to doze off, for as long as a record is turning.
    fn keep_time(&mut self, cx: &mut Context<Self>) {
        if !self.deck.is_playing() {
            self.ticking = None;
            self.awake = None;
        } else if self.ticking.is_none() {
            self.awake = Some(Awake::new("Playing a record"));
            self.ticking = Some(cx.spawn(async move |player, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if player
                        .update(cx, |player, cx| player.tick(Now::get(), cx))
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }

    fn play_of(&self, track: usize, began: u64) -> Option<Play> {
        let (album, track) = (self.album.as_ref()?, self.deck.tracks().get(track)?);
        Some(Play {
            artist: track.artist.clone(),
            track: track.title.clone(),
            album: album.title.clone(),
            album_artist: album.artist.clone(),
            seconds: track.length.seconds(),
            began,
        })
    }

    fn say_now_playing(&self, track: usize, cx: &mut Context<Self>) {
        let (Some(play), Account::SignedIn { session, .. }) =
            (self.play_of(track, 0), &self.account)
        else {
            return;
        };
        if settings::get(cx).notify {
            cx.show_system_notification(SystemNotification {
                // One tag, so that each takes the last one's place.
                tag: "now-playing".into(),
                title: "Now Playing".into(),
                body: format!("{} by {}", play.track, play.artist).into(),
                actions: Vec::new(),
            });
        }
        let session = session.clone();
        cx.spawn(async move |player, cx| {
            if let Err(fault) = lastfm::now_playing(&play, &session).await {
                tracing::warn!("now playing was not taken: {fault}");
                let _ = player.update(cx, |player, cx| player.check_session(&session, &fault, cx));
            }
        })
        .detach();
    }

    // Scrobbles.

    /// The tracks that could still be scrobbled from this record without playing them.
    pub fn left_to_scrobble(&self) -> usize {
        let tracks = self.deck.tracks().iter().enumerate();
        let left = tracks.filter(|(index, track)| {
            !self.marks.contains_key(index) && scrobble_point(track.length).is_some()
        });
        left.count()
    }

    /// Scrobbles what is left of the record all at once, dated one after the other as if it
    /// had just finished. Last.fm takes no plays from the future.
    pub fn scrobble_all(&mut self, now: Now, cx: &mut Context<Self>) {
        if !self.may_play(cx) {
            return;
        }
        let mut began = now.unix;
        let mut plays = Vec::new();
        for (index, track) in self.deck.tracks().iter().enumerate().rev() {
            if self.marks.contains_key(&index) {
                continue;
            }
            began = began.saturating_sub(u64::from(track.length.seconds()));
            if scrobble_point(track.length).is_some() {
                plays.extend(self.play_of(index, began).map(|play| (index, play)));
            }
        }
        // The needle comes off, or what is playing would count a second time.
        self.deck.finish();
        for (index, play) in plays.into_iter().rev() {
            self.marks.insert(index, Mark::Waiting);
            let row = Some((self.loading, index));
            self.unsent.push(Unsent { play, row });
        }
        self.keep_time(cx);
        self.keep_unsent(cx);
        self.send(cx);
        cx.notify();
    }

    pub fn unsent(&self) -> usize {
        self.unsent.len()
    }

    fn keep_unsent(&self, cx: &App) {
        let plays: Vec<&Play> = self.unsent.iter().map(|unsent| &unsent.play).collect();
        settings::keep_unsent(&plays, cx);
    }

    /// Sends what is waiting, oldest first. What cannot be sent now is kept for later.
    fn send(&mut self, cx: &mut Context<Self>) {
        let Account::SignedIn { session, .. } = &self.account else {
            return;
        };
        if self.sending || self.unsent.is_empty() {
            return;
        }
        self.sending = true;
        self.retrying = None;
        let session = session.clone();
        let batch: Vec<Play> = self
            .unsent
            .iter()
            .take(lastfm::BATCH)
            .map(|unsent| unsent.play.clone())
            .collect();
        let outbox = self.outbox;
        cx.spawn(async move |player, cx| {
            let sent = lastfm::scrobble(&batch, &session).await;
            player.update(cx, |player, cx| {
                if player.outbox == outbox {
                    player.sent(batch.len(), sent, &session, cx);
                }
            })
        })
        .detach();
    }

    fn sent(
        &mut self,
        count: usize,
        sent: Result<Vec<bool>, Fault>,
        session: &str,
        cx: &mut Context<Self>,
    ) {
        self.sending = false;
        let taken = match sent {
            Ok(taken) => taken,
            Err(fault)
                if fault.will_pass() || fault.is_signed_out() || fault.is_about_the_app() =>
            {
                tracing::warn!("{count} scrobbles will be sent later: {fault}");
                self.check_session(session, &fault, cx);
                if fault.will_pass() {
                    self.retrying = Some(cx.spawn(async move |player, cx| {
                        cx.background_executor().timer(RETRY).await;
                        let _ = player.update(cx, |player, cx| player.send(cx));
                    }));
                }
                cx.notify();
                return;
            }
            Err(fault) => {
                tracing::error!("Last.fm refused {count} scrobbles: {fault}");
                vec![false; count]
            }
        };
        for (unsent, taken) in self.unsent.drain(..count.min(self.unsent.len())).zip(taken) {
            if let Some((_, track)) = unsent.row.filter(|(loading, _)| *loading == self.loading) {
                let mark = if taken {
                    Mark::Scrobbled
                } else {
                    Mark::Refused
                };
                self.marks.insert(track, mark);
            }
        }
        self.keep_unsent(cx);
        self.send(cx);
        cx.notify();
    }

    // The account.

    /// Signs out if Last.fm says the session it was given is no good. Nothing waiting is
    /// lost: it goes once somebody signs in again.
    fn check_session(&mut self, used: &str, fault: &Fault, cx: &mut Context<Self>) {
        if fault.is_signed_out()
            && matches!(&self.account, Account::SignedIn { session, .. } if session == used)
        {
            session::forget(cx);
            self.stop(cx);
            self.account = Account::SignedOut {
                why: Some(
                    "Last.fm has signed you out. Sign in again to carry on scrobbling.".into(),
                ),
            };
            cx.notify();
        }
    }

    fn signed_in(&mut self, session: String, cx: &mut Context<Self>) {
        self.account = Account::SignedIn {
            session,
            profile: None,
        };
        self.refresh_profile(cx);
        self.send(cx);
        cx.notify();
    }

    pub fn refresh_profile(&mut self, cx: &mut Context<Self>) {
        let Account::SignedIn { session: key, .. } = &self.account else {
            return;
        };
        let key = key.clone();
        cx.spawn(async move |player, cx| {
            let answer = lastfm::profile(&key).await;
            player.update(cx, |player, cx| match (answer, &mut player.account) {
                (Ok(fresh), Account::SignedIn { session, profile }) if *session == key => {
                    *profile = Some(fresh);
                    cx.notify();
                }
                (Ok(_), _) => {}
                (Err(fault), _) => {
                    tracing::warn!("the profile could not be read: {fault}");
                    player.check_session(&key, &fault, cx);
                }
            })
        })
        .detach();
    }

    /// Sends the person to Last.fm to allow the app, and waits for them to do it.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if !lastfm::is_configured() {
            self.account = Account::SignedOut {
                why: Some("This copy of the app was built without its Last.fm key.".into()),
            };
            cx.notify();
            return;
        }
        self.account = Account::Connecting { page: None };
        cx.notify();
        self.signing_in = Some(cx.spawn(async move |player, cx| {
            let signed_in = connect(&player, cx).await;
            let _ = player.update(cx, |player, cx| {
                match signed_in {
                    Ok(session) => {
                        session::save(&session, cx);
                        player.signed_in(session, cx);
                        // They are in their browser, and are done there.
                        cx.activate(true);
                    }
                    Err(why) => player.account = Account::SignedOut { why: Some(why) },
                }
                cx.notify();
            });
        }));
    }

    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        self.signing_in = None;
        self.account = Account::SignedOut { why: None };
        cx.notify();
    }

    /// Forgets the account, and the plays still waiting to go to it: whoever signs in next
    /// may not be who played them.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.signing_in = None;
        self.retrying = None;
        session::forget(cx);
        self.unsent.clear();
        self.sending = false;
        self.outbox += 1;
        self.keep_unsent(cx);
        self.marks.retain(|_, mark| *mark != Mark::Waiting);
        self.account = Account::SignedOut { why: None };
        cx.notify();
    }
}

/// Looks for the lengths Discogs left out of a release, best source first, until every track
/// has one. Stops early, with `None`, when they all do or another album is on.
async fn find_lengths(
    player: &WeakEntity<Player>,
    loading: u64,
    master: Option<u64>,
    info: impl Future<Output = AlbumInfo>,
    cx: &mut AsyncApp,
) -> Option<()> {
    let lacking = |cx: &mut AsyncApp| {
        player
            .update(cx, |player, _| player.lacking(loading))
            .ok()
            .flatten()
    };
    lacking(cx)?;
    if let Some(master) = master {
        for id in discogs::cds(master).await.unwrap_or_default() {
            if let Ok(cd) = discogs::release(id).await {
                let learn = |album: &mut Album| album.learn_lengths(&cd.lengths(), Length::Discogs);
                player
                    .update(cx, |player, cx| player.learn(loading, learn, cx))
                    .ok()?;
            }
            lacking(cx)?;
        }
    }
    let known = info.await.lengths;
    let learn = |album: &mut Album| album.learn_lengths(&known, Length::LastFm);
    player
        .update(cx, |player, cx| player.learn(loading, learn, cx))
        .ok()?;
    // Last.fm has no album for most compilations, but it does have their tracks.
    for (index, track) in lacking(cx)? {
        lacking(cx)?;
        if let Ok(TrackInfo {
            seconds: Some(seconds),
            ..
        }) = lastfm::track(&track.artist, &track.title).await
        {
            let learn = |album: &mut Album| album.tracks[index].length = Length::LastFm(seconds);
            player
                .update(cx, |player, cx| player.learn(loading, learn, cx))
                .ok()?;
        }
    }
    Some(())
}

async fn connect(player: &WeakEntity<Player>, cx: &mut AsyncApp) -> Result<String, String> {
    let token = lastfm::token().await.map_err(|fault| fault.to_string())?;
    let page = lastfm::permission_page(&token);
    let shown = player.update(cx, |player, cx| {
        cx.open_url(&page);
        player.account = Account::Connecting { page: Some(page) };
        cx.notify();
    });
    shown.map_err(|_| String::new())?;
    for _ in 0..PATIENCE / ASK_AGAIN.as_secs() as u32 {
        cx.background_executor().timer(ASK_AGAIN).await;
        match lastfm::session(&token).await {
            Ok(Some(session)) => return Ok(session),
            Ok(None) => {}
            // The connection may be back by the next time.
            Err(fault) if fault.will_pass() => tracing::debug!("still waiting to sign in: {fault}"),
            Err(fault) => return Err(fault.to_string()),
        }
    }
    Err("That took a while, so the app stopped waiting. Try signing in again.".into())
}

/// While this lasts macOS does not put the app to sleep behind other windows, which would
/// stop the clock. The Mac itself still sleeps when it likes.
struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    fn new(reason: &str) -> Self {
        let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep;
        Self(
            NSProcessInfo::processInfo()
                .beginActivityWithOptions_reason(options, &NSString::from_str(reason)),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: this is the token that `beginActivity` gave, ended once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// Finds what was asked for: one album, or several to choose from.
pub enum Found {
    Album(Album),
    Several(Vec<discogs::Hit>),
}

pub async fn find(wanted: discogs::Wanted) -> Result<Found, discogs::Fault> {
    use discogs::Wanted;
    match wanted {
        Wanted::Release(id) => discogs::release(id).await.map(Found::Album),
        Wanted::Master(id) => discogs::master(id).await.map(Found::Album),
        Wanted::Search { artist, text } => discogs::search(artist.as_deref(), &text)
            .await
            .map(Found::Several),
    }
}

/// The line under a title: `Artist — Album`, or only the album when that is who it is by.
pub fn byline(track: &Track, album: &Album) -> String {
    format!("{} — {}", track.artist, album.title)
}
