//! Discogs: finding a record, and reading what is on it.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::album::{Album, Release};
use crate::http::{self, Request, Unreachable};

const API: &str = "https://api.discogs.com";
/// These name the app and nobody's account, so all they open is what anyone can see. A
/// personal token, which version 1 had, acts as the person it belongs to.
const KEY: &str = env!("VINYL_DISCOGS_CONSUMER_KEY");
const SECRET: &str = env!("VINYL_DISCOGS_CONSUMER_SECRET");
/// Results asked for at once. More than a page of these is a sign to search again.
const RESULTS: u32 = 50;

/// What the person typed or pasted into the search field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    Release(u64),
    /// Every pressing of an album. The API names one as the main release.
    Master(u64),
    Search {
        artist: Option<String>,
        text: String,
    },
}

impl Wanted {
    pub fn read(input: &str) -> Option<Self> {
        static ADDRESS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)/(release|master)s?/(\d+)").expect("a pattern"));
        static CODE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)^\[?([rm])(\d+)\]?$").expect("a pattern"));

        let input = input.trim();
        if input.is_empty() {
            return None;
        }
        for (pattern, master) in [(&ADDRESS, "master"), (&CODE, "m")] {
            if let Some(found) = pattern.captures(input) {
                let id = found[2].parse().ok()?;
                return Some(if found[1].eq_ignore_ascii_case(master) {
                    Self::Master(id)
                } else {
                    Self::Release(id)
                });
            }
        }
        // A bare number is a release, unless it is short enough to be an album: "1999".
        if input.len() > 4 && input.chars().all(|c| c.is_ascii_digit()) {
            return input.parse().ok().map(Self::Release);
        }
        let split = [" - ", " – ", " — "]
            .iter()
            .find_map(|dash| input.split_once(dash));
        Some(match split {
            Some((artist, album)) if !artist.trim().is_empty() && !album.trim().is_empty() => {
                Self::Search {
                    artist: Some(artist.trim().into()),
                    text: clean_title(album),
                }
            }
            _ => Self::Search {
                artist: None,
                text: clean_title(input),
            },
        })
    }
}

/// An album's title without what a streaming service adds to it, so that Discogs finds the
/// record: "Rumours (2004 Remaster)" is "Rumours".
pub fn clean_title(title: &str) -> String {
    static EXTRA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\s*(?:",
            r"[(\[][^()\[\]]*\b(?:remaster(?:ed)?|deluxe|expanded|anniversary|special edition|bonus tracks?)\b[^()\[\]]*[)\]]",
            r"|\s-\s(?:\d{4}\s+)?(?:digital\s+)?remaster(?:ed)?(?:\s+\d{4})?(?:\s+version)?",
            r")\s*$",
        ))
        .expect("a pattern")
    });
    let mut title = title.trim();
    while let Some(extra) = EXTRA.find(title) {
        // A title that is nothing but this is a title.
        if extra.start() == 0 {
            break;
        }
        title = title[..extra.start()].trim_end();
    }
    title.to_owned()
}

/// One record in a list of results.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Hit {
    pub id: u64,
    /// `Artist - Title`, as Discogs gives it.
    pub title: String,
    #[serde(default)]
    pub year: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
    #[serde(default)]
    pub format: Vec<String>,
    #[serde(default)]
    pub label: Vec<String>,
    #[serde(default)]
    pub country: Option<String>,
}

impl Hit {
    fn is_vinyl(&self) -> bool {
        self.format
            .iter()
            .map(|f| f.to_lowercase())
            .any(|f| f.contains("vinyl") || f.contains("lp") || f.contains("12\""))
    }

    /// What tells this pressing from the others: `1977 · Vinyl, LP · UK · Harvest`.
    pub fn details(&self) -> String {
        let mut formats: Vec<&str> = Vec::new();
        for format in self
            .format
            .iter()
            .map(String::as_str)
            .filter(|f| !f.eq_ignore_ascii_case("album"))
        {
            if !formats.contains(&format) {
                formats.push(format);
            }
        }
        let parts = [
            self.year.clone(),
            Some(formats.join(", ")),
            self.country.clone(),
            self.label.first().cloned(),
        ];
        parts
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Why Discogs could not help, in words for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Unreachable(String),
    NotFound,
    Busy,
    /// The app's key is missing or refused. Nothing the person can fix.
    NotAllowed,
    Odd(u16),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "Couldn’t reach Discogs. {reason}"),
            Self::NotFound => f.write_str("Discogs has no release with that number."),
            Self::Busy => f.write_str("Discogs is asking for a pause. Try again in a minute."),
            Self::NotAllowed => {
                f.write_str("Discogs didn’t accept this copy of the app. Check for an update.")
            }
            Self::Odd(status) => write!(
                f,
                "Discogs answered in a way the app doesn’t understand ({status})."
            ),
        }
    }
}

impl From<Unreachable> for Fault {
    fn from(Unreachable(reason): Unreachable) -> Self {
        Self::Unreachable(reason)
    }
}

async fn read<T: DeserializeOwned>(address: String) -> Result<T, Fault> {
    let app = format!("Discogs key={KEY}, secret={SECRET}");
    let answer = http::send(Request::get(address).header("Authorization", app)).await?;
    match answer.status {
        200 => serde_json::from_slice(&answer.body).map_err(|error| {
            tracing::warn!("Discogs' answer could not be read: {error}");
            Fault::Odd(200)
        }),
        401 | 403 => Err(Fault::NotAllowed),
        404 => Err(Fault::NotFound),
        429 => Err(Fault::Busy),
        status => Err(Fault::Odd(status)),
    }
}

pub async fn release(id: u64) -> Result<Album, Fault> {
    read::<Release>(format!("{API}/releases/{id}"))
        .await
        .map(Album::from)
}

pub async fn master(id: u64) -> Result<Album, Fault> {
    #[derive(Deserialize)]
    struct Master {
        main_release: u64,
    }
    let master: Master = read(format!("{API}/masters/{id}")).await?;
    release(master.main_release).await
}

/// CDs of the same album, oldest first, and no more than are worth asking about. A CD has
/// its times printed on it far more often than a record does.
pub async fn cds(master: u64) -> Result<Vec<u64>, Fault> {
    #[derive(Deserialize)]
    struct Page {
        versions: Vec<Version>,
    }
    #[derive(Deserialize)]
    struct Version {
        id: u64,
    }
    let terms = [
        ("format", "CD".into()),
        ("sort", "released".into()),
        ("sort_order", "asc".into()),
        ("per_page", "3".into()),
    ];
    let page: Page = read(format!(
        "{API}/masters/{master}/versions?{}",
        http::query(&terms)
    ))
    .await?;
    Ok(page
        .versions
        .into_iter()
        .map(|version| version.id)
        .collect())
}

/// Vinyl releases that match.
pub async fn search(artist: Option<&str>, text: &str) -> Result<Vec<Hit>, Fault> {
    let hits = match artist {
        Some(artist) => {
            let exact = hits(&[("artist", artist.into()), ("release_title", text.into())]).await?;
            // The names may not be quite Discogs' own, so look more loosely before giving up.
            if exact.is_empty() {
                hits(&[("q", format!("{artist} {text}"))]).await?
            } else {
                exact
            }
        }
        None => hits(&[("q", text.into())]).await?,
    };
    Ok(hits)
}

async fn hits(terms: &[(&str, String)]) -> Result<Vec<Hit>, Fault> {
    #[derive(Deserialize)]
    struct Page {
        results: Vec<Hit>,
    }
    let mut terms = terms.to_vec();
    terms.extend([
        ("type", "release".into()),
        ("format", "vinyl".into()),
        ("per_page", RESULTS.to_string()),
    ]);
    let page: Page = read(format!("{API}/database/search?{}", http::query(&terms))).await?;
    Ok(page.results.into_iter().filter(Hit::is_vinyl).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search_for(artist: Option<&str>, text: &str) -> Option<Wanted> {
        Some(Wanted::Search {
            artist: artist.map(Into::into),
            text: text.into(),
        })
    }

    #[test]
    fn numbers_codes_and_addresses_name_a_release() {
        for input in [
            "249504",
            " [r249504] ",
            "r249504",
            "https://www.discogs.com/release/249504-Artist-Title",
            "discogs.com/releases/249504",
        ] {
            assert_eq!(
                Wanted::read(input),
                Some(Wanted::Release(249_504)),
                "{input}"
            );
        }
        for input in [
            "https://www.discogs.com/master/10362-Pink-Floyd",
            "[m10362]",
        ] {
            assert_eq!(Wanted::read(input), Some(Wanted::Master(10_362)), "{input}");
        }
        assert_eq!(Wanted::read("   "), None);
    }

    #[test]
    fn everything_else_is_searched_for() {
        assert_eq!(Wanted::read("1999"), search_for(None, "1999"));
        assert_eq!(Wanted::read("AC/DC"), search_for(None, "AC/DC"));
        assert_eq!(Wanted::read("Jay-Z"), search_for(None, "Jay-Z"));
        assert_eq!(
            Wanted::read("Fleetwood Mac - Rumours (Deluxe Edition)"),
            search_for(Some("Fleetwood Mac"), "Rumours")
        );
        assert_eq!(
            Wanted::read("a-ha – Hunting High and Low"),
            search_for(Some("a-ha"), "Hunting High and Low")
        );
    }

    #[test]
    fn titles_lose_what_streaming_adds_and_nothing_else() {
        for (given, clean) in [
            ("Rumours (Remastered)", "Rumours"),
            ("Rumours (2004 Remaster)", "Rumours"),
            ("Rumours (Super Deluxe) [Remastered 2015]", "Rumours"),
            ("OK Computer (20th Anniversary Edition)", "OK Computer"),
            ("Heroes - 2017 Remaster", "Heroes"),
            ("Blue - Remastered 2021", "Blue"),
            ("Wish You Were Here (Live)", "Wish You Were Here (Live)"),
            (
                "(What’s the Story) Morning Glory?",
                "(What’s the Story) Morning Glory?",
            ),
            ("Remastered", "Remastered"),
        ] {
            assert_eq!(clean_title(given), clean, "{given}");
        }
    }

    #[test]
    fn a_hit_says_which_pressing_it_is() {
        let hit: Hit = serde_json::from_str(
            r#"{"id": 1, "title": "A - B", "year": "1977", "format": ["Vinyl", "LP", "Album", "LP"], "label": ["Harvest", "EMI"], "country": "UK"}"#,
        )
        .expect("a hit");
        assert_eq!(hit.details(), "1977 · Vinyl, LP · UK · Harvest");
        assert!(hit.is_vinyl());
        assert!(
            !Hit {
                format: vec!["CD".into()],
                ..hit
            }
            .is_vinyl()
        );
    }
}
