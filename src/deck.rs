//! The turntable: which track is playing, how far in it is, and when it counts.
//!
//! The deck knows nothing of the clock on the wall or of Last.fm. It is told the time and
//! answers with what has happened since, so all of it can be tested without waiting.

use std::time::{Duration, Instant};

use crate::album::{Length, Track};

/// Last.fm counts a play at half the track, or at four minutes if that is sooner.
const ENOUGH: u32 = 240;
/// Last.fm does not count a track this short, or shorter.
const TOO_SHORT: u32 = 30;

/// How far into a track it counts as played, in seconds. `None` when it never does.
pub fn scrobble_point(length: Length) -> Option<u32> {
    let seconds = length.seconds();
    (seconds > TOO_SHORT).then(|| (seconds / 2).min(ENOUGH))
}

/// Something the rest of the app acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happening {
    /// This track is now on.
    NowPlaying(usize),
    /// Enough of this track has played to count. `began` is in Unix time.
    Counted { track: usize, began: u64 },
    /// The last track ended.
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Still,
    /// Turning since this moment.
    Turning(Instant),
}

/// A moment, on both clocks: one that only goes forward, and the one on the wall.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub instant: Instant,
    pub unix: u64,
}

impl Now {
    pub fn get() -> Self {
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now = Self {
            instant: Instant::now(),
            unix: unix.map_or(0, |d| d.as_secs()),
        };
        #[cfg(debug_assertions)]
        let now = now.after(crate::demo::ahead());
        now
    }

    #[cfg(any(test, debug_assertions))]
    pub(crate) fn after(self, time: Duration) -> Self {
        Self {
            instant: self.instant + time,
            unix: self.unix + time.as_secs(),
        }
    }
}

#[derive(Debug)]
pub struct Deck {
    tracks: Vec<Track>,
    at: usize,
    motion: Motion,
    /// How much of the track had played when the record last started turning.
    played: Duration,
    /// When the track began, once it has.
    began: Option<u64>,
    counted: bool,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            at: 0,
            motion: Motion::Still,
            played: Duration::ZERO,
            began: None,
            counted: false,
        }
    }
}

impl Deck {
    pub fn new(tracks: Vec<Track>) -> Self {
        Self {
            tracks,
            ..Self::default()
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn track(&self) -> Option<&Track> {
        self.tracks.get(self.at)
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn is_playing(&self) -> bool {
        matches!(self.motion, Motion::Turning(_))
    }

    /// Whether the track has been started, playing or paused.
    pub fn is_under_way(&self) -> bool {
        self.began.is_some()
    }

    pub fn has_previous(&self) -> bool {
        self.at > 0
    }

    pub fn has_next(&self) -> bool {
        self.at + 1 < self.tracks.len()
    }

    /// Takes better lengths for the same tracks without lifting the needle.
    pub fn relabel(&mut self, tracks: Vec<Track>) {
        debug_assert_eq!(tracks.len(), self.tracks.len());
        self.tracks = tracks;
    }

    /// How much of the track has played.
    pub fn elapsed(&self, now: Instant) -> Duration {
        match self.motion {
            Motion::Still => self.played,
            Motion::Turning(since) => self.played + now.saturating_duration_since(since),
        }
    }

    #[must_use]
    pub fn play(&mut self, now: Now) -> Vec<Happening> {
        if self.is_playing() || self.tracks.is_empty() {
            return Vec::new();
        }
        self.motion = Motion::Turning(now.instant);
        self.began.get_or_insert(now.unix);
        vec![Happening::NowPlaying(self.at)]
    }

    pub fn pause(&mut self, now: Now) {
        self.played = self.elapsed(now.instant);
        self.motion = Motion::Still;
    }

    /// Puts the needle at the start of a track, and plays it.
    #[must_use]
    pub fn play_from(&mut self, track: usize, now: Now) -> Vec<Happening> {
        if track >= self.tracks.len() {
            return Vec::new();
        }
        self.cue(track);
        self.play(now)
    }

    /// Lifts the needle and goes back to the start, as at the end of the record.
    pub fn finish(&mut self) {
        self.cue(0);
    }

    /// Moves to the start of a track and carries on as before: playing if it was.
    #[must_use]
    pub fn skip_to(&mut self, track: usize, now: Now) -> Vec<Happening> {
        if self.is_playing() {
            self.play_from(track, now)
        } else {
            if track < self.tracks.len() {
                self.cue(track);
            }
            Vec::new()
        }
    }

    fn cue(&mut self, track: usize) {
        *self = Self {
            at: track,
            ..Self::new(std::mem::take(&mut self.tracks))
        };
    }

    /// Catches up with the time. A tick can be late, because the Mac was busy or asleep, so
    /// it may bring several tracks' worth of news; each is dated when it happened.
    #[must_use]
    pub fn tick(&mut self, now: Now) -> Vec<Happening> {
        let mut news = Vec::new();
        while self.is_playing() {
            let Some(length) = self.track().map(|track| track.length) else {
                break;
            };
            let elapsed = self.elapsed(now.instant);
            let began = self.began.unwrap_or(now.unix);

            if !self.counted
                && scrobble_point(length).is_some_and(|point| elapsed.as_secs() >= u64::from(point))
            {
                self.counted = true;
                news.push(Happening::Counted {
                    track: self.at,
                    began,
                });
            }
            let whole = Duration::from_secs(u64::from(length.seconds()));
            if elapsed < whole {
                break;
            }
            if !self.has_next() {
                self.finish();
                news.push(Happening::Finished);
                break;
            }
            let over = elapsed - whole;
            self.cue(self.at + 1);
            self.motion = Motion::Turning(now.instant);
            self.played = over;
            self.began = Some(now.unix.saturating_sub(over.as_secs()));
            news.push(Happening::NowPlaying(self.at));
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(lengths: &[u32]) -> Deck {
        let track = |(i, seconds): (usize, &u32)| Track {
            position: format!("A{}", i + 1),
            title: format!("Track {}", i + 1),
            artist: "Artist".into(),
            length: Length::Discogs(*seconds),
        };
        Deck::new(lengths.iter().enumerate().map(track).collect())
    }

    /// The clocks, some seconds after the test began.
    struct Clock(Instant);

    impl Clock {
        fn at(&self, seconds: u64) -> Now {
            Now {
                instant: self.0 + Duration::from_secs(seconds),
                unix: 1_000_000 + seconds,
            }
        }
    }

    fn clock() -> Clock {
        Clock(Instant::now())
    }

    #[test]
    fn half_a_track_counts_once_dated_from_its_start() {
        let (mut deck, clock) = (deck(&[200, 200]), clock());
        assert_eq!(deck.play(clock.at(5)), [Happening::NowPlaying(0)]);
        assert_eq!(deck.tick(clock.at(104)), []);
        assert_eq!(
            deck.tick(clock.at(105)),
            [Happening::Counted {
                track: 0,
                began: 1_000_005
            }]
        );
        assert_eq!(deck.tick(clock.at(150)), []);
    }

    #[test]
    fn four_minutes_is_enough_of_a_long_track() {
        assert_eq!(scrobble_point(Length::Discogs(1200)), Some(240));
        assert_eq!(scrobble_point(Length::Discogs(100)), Some(50));
        assert_eq!(scrobble_point(Length::Discogs(30)), None);
        assert_eq!(scrobble_point(Length::Assumed), Some(90));
    }

    #[test]
    fn pausing_keeps_the_place_and_does_not_count_twice() {
        let (mut deck, clock) = (deck(&[100]), clock());
        let _ = deck.play(clock.at(0));
        assert_eq!(deck.tick(clock.at(60)).len(), 1);
        deck.pause(clock.at(60));
        assert_eq!(deck.elapsed(clock.at(500).instant).as_secs(), 60);
        let _ = deck.play(clock.at(500));
        assert_eq!(deck.tick(clock.at(520)), []);
        assert_eq!(deck.tick(clock.at(540)), [Happening::Finished]);
    }

    #[test]
    fn the_next_track_follows_on() {
        let (mut deck, clock) = (deck(&[100, 100]), clock());
        let _ = deck.play(clock.at(0));
        let _ = deck.tick(clock.at(99));
        assert_eq!(deck.tick(clock.at(101)), [Happening::NowPlaying(1)]);
        assert_eq!(deck.elapsed(clock.at(101).instant).as_secs(), 1);
        assert_eq!(
            deck.tick(clock.at(150)),
            [Happening::Counted {
                track: 1,
                began: 1_000_100
            }]
        );
    }

    #[test]
    fn a_late_tick_brings_everything_it_missed() {
        let (mut deck, clock) = (deck(&[100, 100, 100]), clock());
        let _ = deck.play(clock.at(0));
        assert_eq!(
            deck.tick(clock.at(260)),
            [
                Happening::Counted {
                    track: 0,
                    began: 1_000_000
                },
                Happening::NowPlaying(1),
                Happening::Counted {
                    track: 1,
                    began: 1_000_100
                },
                Happening::NowPlaying(2),
                Happening::Counted {
                    track: 2,
                    began: 1_000_200
                },
            ]
        );
    }

    #[test]
    fn the_end_of_the_album_goes_back_to_the_start() {
        let (mut deck, clock) = (deck(&[100, 100]), clock());
        let _ = deck.play_from(1, clock.at(0));
        assert_eq!(deck.tick(clock.at(100)).last(), Some(&Happening::Finished));
        assert!(!deck.is_playing() && !deck.is_under_way());
        assert_eq!(deck.at(), 0);
    }

    #[test]
    fn skipping_starts_the_track_afresh() {
        let (mut deck, clock) = (deck(&[100, 100]), clock());
        // Paused, it only moves.
        assert_eq!(deck.skip_to(1, clock.at(0)), []);
        assert!(!deck.is_playing());
        // Playing, it plays on.
        let _ = deck.play(clock.at(0));
        assert_eq!(deck.tick(clock.at(60)).len(), 1);
        assert_eq!(deck.skip_to(0, clock.at(60)), [Happening::NowPlaying(0)]);
        assert_eq!(
            deck.tick(clock.at(110)),
            [Happening::Counted {
                track: 0,
                began: 1_000_060
            }]
        );
        // There is nothing past the end.
        assert_eq!(deck.skip_to(9, clock.at(120)), []);
        assert_eq!(deck.at(), 0);
    }

    #[test]
    fn an_empty_deck_does_nothing() {
        let (mut deck, clock) = (Deck::default(), clock());
        assert_eq!(deck.play(clock.at(0)), []);
        assert_eq!(deck.tick(clock.at(9)), []);
        assert!(!deck.has_next() && !deck.has_previous());
    }
}
