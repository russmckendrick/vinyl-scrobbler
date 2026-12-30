//! An album as the app plays it, and how Discogs writes one down.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

/// What a track is taken to last when neither Discogs nor Last.fm says.
pub const ASSUMED_SECONDS: u32 = 180;

/// How long a track lasts, and who says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Discogs(u32),
    /// Often from another edit of the track, so not to be relied on.
    LastFm(u32),
    /// Nobody knows; see [`ASSUMED_SECONDS`].
    Assumed,
}

impl Length {
    pub fn seconds(self) -> u32 {
        match self {
            Self::Discogs(seconds) | Self::LastFm(seconds) => seconds,
            Self::Assumed => ASSUMED_SECONDS,
        }
    }

    /// `4:05`, or `~3:00` when it is a guess or not far from one.
    pub fn label(self) -> String {
        let guess = if matches!(self, Self::Discogs(_)) {
            ""
        } else {
            "~"
        };
        format!("{guess}{}", clock(self.seconds()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// As printed on the label: `A1`, `B2`, `1-04`.
    pub position: String,
    pub title: String,
    pub artist: String,
    pub length: Length,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    /// The release's page on discogs.com.
    pub url: Option<String>,
    /// Discogs' own picture of the sleeve.
    pub cover: Option<String>,
    /// What Discogs files every pressing of this album under.
    pub master: Option<u64>,
    pub tracks: Vec<Track>,
}

impl Album {
    /// The lengths printed on this release, by title.
    pub fn lengths(&self) -> Vec<(String, u32)> {
        let printed = self.tracks.iter().filter_map(|track| match track.length {
            Length::Discogs(seconds) => Some((track.title.clone(), seconds)),
            _ => None,
        });
        printed.collect()
    }

    /// Fills in the lengths that are missing with these, by title. `from` says whose they
    /// are.
    pub fn learn_lengths(&mut self, known: &[(String, u32)], from: fn(u32) -> Length) {
        let known: Vec<_> = known
            .iter()
            .map(|(name, seconds)| (plain(name), *seconds))
            .collect();
        let titles: Vec<_> = self
            .tracks
            .iter()
            .map(|track| plain(&track.title))
            .collect();
        for (index, track) in self.tracks.iter_mut().enumerate() {
            if track.length != Length::Assumed {
                continue;
            }
            // An album can have a title twice, as "In the Flesh?" and "In the Flesh". The
            // second is the second in both lists.
            let title = &titles[index];
            let before = titles[..index]
                .iter()
                .filter(|other| *other == title)
                .count();
            let same = || known.iter().filter(|(name, _)| name == title);
            if let Some((_, seconds)) = same().nth(before).or_else(|| same().next()) {
                track.length = from(*seconds);
            }
        }
    }
}

/// A title with everything but its letters and digits taken out, for comparing two
/// services' spellings of it.
fn plain(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `245` as `4:05`, and an hour or more as `1:02:03`.
pub fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// `4:05` or `1:02:03` in seconds. `None` for anything else, and for nothing at all.
pub fn parse_clock(text: &str) -> Option<u32> {
    let parts: Vec<u32> = text
        .trim()
        .split(':')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let seconds = match parts[..] {
        [minutes, seconds] => minutes * 60 + seconds,
        [hours, minutes, seconds] => hours * 3600 + minutes * 60 + seconds,
        _ => return None,
    };
    (seconds > 0).then_some(seconds)
}

/// The heading a track is listed under: `Side A` for `A3`, `Disc 2` for `2-04`. `None`
/// for a plain number, which needs no heading.
pub fn side(position: &str) -> Option<String> {
    let position = position.trim();
    if let Some((disc, _)) = position.split_once(['-', '.'])
        && !disc.is_empty()
        && disc.chars().all(|c| c.is_ascii_digit())
    {
        return Some(format!("Disc {disc}"));
    }
    let letters: String = position
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    match letters.len() {
        1 | 2 => Some(format!("Side {}", letters.to_uppercase())),
        _ => None,
    }
}

/// Whether a position is a track's own, as `A1`, `B`, `12` and `2-03` are, and not a part's
/// of a track, as `A1a` and `B2.IV` are.
fn is_whole(position: &str) -> bool {
    static WHOLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([A-Z]{1,2}|[A-Za-z]{0,2}\d+|([A-Z]{0,3}\d+)[-.]\d+)$").expect("a pattern")
    });
    WHOLE.is_match(position)
}

/// Whether a title says nothing on its own: `Part IV`, `2`.
fn is_numbered(title: &str) -> bool {
    static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^((part|pt|movement|section)\b\.?\s*)?([ivxlc]+|\d+)\.?$")
            .expect("a pattern")
    });
    NUMBERED.is_match(title)
}

/// A title without the odd spaces some are typed with.
fn tidy(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Everybody a record is by, as far as they share it: `Robert Plant & Alison Krauss`. Not
/// those who are only featured, or play for them.
fn everybody(credits: &[Credit]) -> Option<String> {
    let mut names = String::new();
    for credit in credits {
        names.push_str(&artist_name(&credit.name));
        if !matches!(
            credit.join.trim().to_lowercase().as_str(),
            "&" | "|" | "+" | "and"
        ) {
            break;
        }
        names.push_str(" & ");
    }
    let names = names.trim_end_matches(" & ").to_owned();
    (!names.is_empty()).then_some(names)
}

/// Discogs tells artists with one name apart with a number, `Nirvana (2)`, which is not
/// part of the name.
pub fn artist_name(name: &str) -> String {
    let name = name.trim();
    if let Some((before, number)) = name.strip_suffix(')').and_then(|n| n.rsplit_once(" ("))
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
    {
        return before.trim_end().to_owned();
    }
    name.to_owned()
}

/// A release as the Discogs API gives it: only what the app uses.
#[derive(Debug, Deserialize)]
pub struct Release {
    id: u64,
    title: String,
    #[serde(default)]
    artists: Vec<Credit>,
    #[serde(default)]
    tracklist: Vec<Entry>,
    year: Option<u32>,
    #[serde(default)]
    images: Vec<Picture>,
    uri: Option<String>,
    master_id: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Credit {
    name: String,
    /// What comes between this name and the next.
    #[serde(default)]
    join: String,
}

#[derive(Debug, Deserialize)]
struct Entry {
    #[serde(default)]
    position: String,
    title: String,
    #[serde(default)]
    duration: String,
    /// The performers, where they are not the album's: compilations have them.
    #[serde(default)]
    artists: Vec<Credit>,
    /// The parts of a suite or a medley.
    #[serde(default)]
    sub_tracks: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Picture {
    #[serde(default)]
    uri: String,
    #[serde(rename = "type", default)]
    kind: String,
}

impl Entry {
    fn track(&self, title: String, album_artist: &str, suite: Option<&Entry>) -> Track {
        let by = everybody(&self.artists).or_else(|| everybody(&suite?.artists));
        Track {
            position: self.position.trim().trim_end_matches(['.', ')']).to_owned(),
            title,
            artist: by.unwrap_or_else(|| album_artist.to_owned()),
            length: parse_clock(&self.duration).map_or(Length::Assumed, Length::Discogs),
        }
    }

    /// The tracks this stands for: one, none for a heading, or several for a suite whose
    /// parts are tracks of their own.
    fn tracks(&self, album_artist: &str) -> Vec<Track> {
        let title = tidy(&self.title);
        if !self.position.trim().is_empty() {
            return vec![self.track(title, album_artist, None)];
        }
        let parts: Vec<_> = self
            .sub_tracks
            .iter()
            .filter(|part| !part.position.trim().is_empty())
            .collect();
        if parts.is_empty() {
            return Vec::new();
        }
        if !title.is_empty() && !parts.iter().any(|part| is_whole(part.position.trim())) {
            // "Supper's Ready", from B2.a to B2.g, is one track on the record.
            let mut whole = self.track(title, album_artist, None);
            whole.position = in_common(&parts);
            if whole.length == Length::Assumed {
                let lengths: Option<Vec<_>> = parts
                    .iter()
                    .map(|part| parse_clock(&part.duration))
                    .collect();
                whole.length =
                    lengths.map_or(Length::Assumed, |all| Length::Discogs(all.iter().sum()));
            }
            return vec![whole];
        }
        let named = |part: &Entry| {
            let own = tidy(&part.title);
            if is_numbered(&own) && !title.is_empty() {
                format!("{title}, {own}")
            } else {
                own
            }
        };
        parts
            .into_iter()
            .map(|part| part.track(named(part), album_artist, Some(self)))
            .collect()
    }
}

/// What the positions of a track's parts all start with: `B2` for `B2.a` and `B2.b`.
fn in_common(parts: &[&Entry]) -> String {
    let mut common = parts.first().map_or("", |part| part.position.trim());
    for part in parts {
        let same = common
            .char_indices()
            .zip(part.position.trim().chars())
            .take_while(|((_, a), b)| a == b);
        let end = same.last().map_or(0, |((at, c), _)| at + c.len_utf8());
        common = &common[..end];
    }
    // `A-I` is the start of `A-II` too, but it is a part's own position and not the track's.
    if parts.iter().any(|part| part.position.trim() == common) {
        common = common
            .rfind(|c: char| !c.is_alphanumeric())
            .map_or(common, |at| &common[..at]);
    }
    common
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .to_owned()
}

impl From<Release> for Album {
    fn from(release: Release) -> Self {
        let artist = everybody(&release.artists).unwrap_or_default();
        let tracks = release
            .tracklist
            .iter()
            .flat_map(|entry| entry.tracks(&artist))
            .collect();
        let cover = release
            .images
            .iter()
            .find(|i| i.kind == "primary")
            .or(release.images.first());
        Self {
            id: release.id,
            title: tidy(&release.title),
            artist,
            year: release.year.filter(|year| *year > 0),
            url: release.uri,
            cover: cover
                .map(|image| image.uri.clone())
                .filter(|uri| !uri.is_empty()),
            master: release.master_id.filter(|id| *id > 0),
            tracks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(json: &str) -> Album {
        serde_json::from_str::<Release>(json)
            .expect("a release")
            .into()
    }

    #[test]
    fn a_release_becomes_an_album_in_the_order_it_is_printed() {
        let album = album(
            r#"{"id": 7, "title": "Long Player", "year": 1977, "uri": "https://www.discogs.com/release/7",
                "artists": [{"name": "The Needles (3)"}],
                "images": [{"type": "secondary", "uri": "back.jpg"}, {"type": "primary", "uri": "front.jpg"}],
                "tracklist": [
                    {"position": "", "type_": "heading", "title": "Side one", "duration": ""},
                    {"position": "A1", "title": "First", "duration": "3:00"},
                    {"position": "A2", "title": "Second", "duration": ""},
                    {"position": "A10", "title": "Tenth", "duration": "1:02:03"},
                    {"position": "B1", "title": "Other Side", "duration": "4:05"}]}"#,
        );
        assert_eq!(album.artist, "The Needles");
        assert_eq!(album.cover.as_deref(), Some("front.jpg"));
        let order: Vec<_> = album
            .tracks
            .iter()
            .map(|t| (t.position.as_str(), t.length))
            .collect();
        assert_eq!(
            order,
            [
                ("A1", Length::Discogs(180)),
                ("A2", Length::Assumed),
                ("A10", Length::Discogs(3723)),
                ("B1", Length::Discogs(245)),
            ]
        );
    }

    #[test]
    fn a_compilation_credits_each_track_to_its_own_artist() {
        let album = album(
            r#"{"id": 1, "title": "Now", "artists": [{"name": "Various"}], "tracklist": [
                {"position": "A1", "title": "One", "artists": [{"name": "Alpha (2)"}]},
                {"position": "A2", "title": "Two"}]}"#,
        );
        assert_eq!(album.tracks[0].artist, "Alpha");
        assert_eq!(album.tracks[1].artist, "Various");
    }

    fn titles(album: &Album) -> Vec<(&str, &str)> {
        album
            .tracks
            .iter()
            .map(|t| (t.position.as_str(), t.title.as_str()))
            .collect()
    }

    /// These are as Discogs has them.
    #[test]
    fn a_suite_that_is_one_track_is_played_as_one() {
        let album = album(
            r#"{"id": 1, "title": "Foxtrot", "artists": [{"name": "Genesis"}], "tracklist": [
                {"position": "", "type_": "index", "title": "2112", "duration": "20:34", "sub_tracks": [
                    {"position": "A-I", "title": "Overture"}, {"position": "A-II", "title": "The Temples Of Syrinx"},
                    {"position": "A-IV", "title": "Presentation"}]},
                {"position": "", "type_": "index", "title": "Supper's Ready", "duration": "", "sub_tracks": [
                    {"position": "B2.a", "title": "Lover's Leap", "duration": "3:00"},
                    {"position": "B2.b", "title": "Willow Farm", "duration": "4:30"}]},
                {"position": "", "type_": "index", "title": "Shine On (parts 1-5)", "duration": "", "sub_tracks": [
                    {"position": "C.a)1", "title": "Part 1"}, {"position": "C.a)2", "title": "Part 2", "duration": "1:00"}]}]}"#,
        );
        assert_eq!(
            titles(&album),
            [
                ("A", "2112"),
                ("B2", "Supper's Ready"),
                ("C.a", "Shine On (parts 1-5)")
            ]
        );
        let lengths: Vec<_> = album.tracks.iter().map(|t| t.length).collect();
        assert_eq!(
            lengths,
            [Length::Discogs(1234), Length::Discogs(450), Length::Assumed]
        );
        assert_eq!(side(&album.tracks[2].position).as_deref(), Some("Side C"));
    }

    #[test]
    fn a_suite_of_whole_tracks_is_played_as_its_parts() {
        let album = album(
            r#"{"id": 1, "title": "Suites", "artists": [{"name": "A"}], "tracklist": [
                {"position": "", "type_": "index", "title": "Symphonie Nr. 5", "sub_tracks": [
                    {"position": "A1", "title": "1. Satz: Allegro Con Brio"}, {"position": "B1", "title": "Part II"}]},
                {"position": "B2", "title": "5.  8.  6.", "duration": "9:00", "sub_tracks": [{"position": "", "title": "x"}]}]}"#,
        );
        let expected = [
            ("A1", "1. Satz: Allegro Con Brio"),
            ("B1", "Symphonie Nr. 5, Part II"),
            ("B2", "5. 8. 6."),
        ];
        assert_eq!(titles(&album), expected);
    }

    #[test]
    fn those_who_share_a_record_are_all_named() {
        let by = |credits: &str| {
            album(&format!(
                r#"{{"id": 1, "title": "T", "artists": {credits}, "tracklist": []}}"#
            ))
            .artist
        };
        assert_eq!(
            by(
                r#"[{"name": "Robert Plant", "join": "|"}, {"name": "Alison Krauss (2)", "join": ""}]"#
            ),
            "Robert Plant & Alison Krauss"
        );
        assert_eq!(
            by(r#"[{"name": "Blackstreet", "join": "Feat."}, {"name": "Dr. Dre"}]"#),
            "Blackstreet"
        );
        assert_eq!(
            by(r#"[{"name": "Beethoven", "join": "-"}, {"name": "Karajan"}]"#),
            "Beethoven"
        );
        assert_eq!(by("[]"), "");
    }

    #[test]
    fn lengths_only_fill_the_gaps() {
        let mut album = album(
            r#"{"id": 1, "title": "T", "artists": [{"name": "A"}], "tracklist": [
                {"position": "A1", "title": "In The Flesh?", "duration": ""},
                {"position": "A2", "title": "Known", "duration": "3:00"},
                {"position": "A3", "title": "Unknown", "duration": ""},
                {"position": "B1", "title": "In the Flesh", "duration": ""}]}"#,
        );
        let cd = [
            ("In The Flesh?".into(), 196),
            ("Known".into(), 999),
            ("In The Flesh".into(), 255),
        ];
        album.learn_lengths(&cd, Length::Discogs);
        album.learn_lengths(&[("in the flesh".into(), 1)], Length::LastFm);
        let lengths: Vec<_> = album.tracks.iter().map(|t| t.length).collect();
        assert_eq!(
            lengths,
            [
                Length::Discogs(196),
                Length::Discogs(180),
                Length::Assumed,
                Length::Discogs(255)
            ]
        );
        assert_eq!(album.lengths().len(), 3);
        assert_eq!(
            [Length::Discogs(65), Length::LastFm(65)].map(Length::label),
            ["1:05", "~1:05"]
        );
    }

    #[test]
    fn clocks_read_back_as_they_are_written() {
        for (text, seconds) in [
            ("0:07", 7),
            ("4:05", 245),
            ("61:00", 3660),
            ("1:02:03", 3723),
        ] {
            assert_eq!(parse_clock(text), Some(seconds), "{text}");
        }
        for odd in ["", "3", "a:b", "0:00", "1:2:3:4"] {
            assert_eq!(parse_clock(odd), None, "{odd}");
        }
        assert_eq!(clock(245), "4:05");
        assert_eq!(clock(3723), "1:02:03");
    }

    #[test]
    fn sides_and_discs_are_told_apart() {
        for (position, heading) in [
            ("A1", "Side A"),
            ("b12", "Side B"),
            ("AA", "Side AA"),
            ("2-04", "Disc 2"),
            ("1.3", "Disc 1"),
        ] {
            assert_eq!(side(position).as_deref(), Some(heading), "{position}");
        }
        for plain in ["7", "", "Video 1"] {
            assert_eq!(side(plain), None, "{plain}");
        }
    }

    #[test]
    fn only_a_number_is_taken_off_an_artist() {
        assert_eq!(artist_name("Nirvana (2)"), "Nirvana");
        assert_eq!(artist_name("Sunn O)))"), "Sunn O)))");
        assert_eq!(artist_name("Prince (The Artist)"), "Prince (The Artist)");
    }
}
