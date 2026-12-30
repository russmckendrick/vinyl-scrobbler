//! Last.fm: signing in, saying what is playing, scrobbling, and what it knows of an album.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{self, Request, Unreachable};

const API: &str = "https://ws.audioscrobbler.com/2.0/";
const KEY: &str = env!("VINYL_LASTFM_API_KEY");
const SECRET: &str = env!("VINYL_LASTFM_API_SECRET");
/// The most scrobbles Last.fm takes at once.
pub const BATCH: usize = 50;
/// The picture of a star that Last.fm gives when it has no artwork.
const NO_ARTWORK: &str = "2a96cbd8b46e442fc41c2b86b821562f";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Unreachable(String),
    /// Last.fm said no, with one of its numbered reasons.
    Refused {
        code: u32,
        message: String,
    },
    Odd(u16),
}

impl Fault {
    /// The session has been withdrawn: the person has to sign in again.
    pub fn is_signed_out(&self) -> bool {
        matches!(self, Self::Refused { code: 4 | 9, .. })
    }

    /// The person has not allowed the app yet.
    fn is_waiting(&self) -> bool {
        matches!(self, Self::Refused { code: 14, .. })
    }

    /// Last.fm refuses the app itself: its key is wrong (10), signs badly (13) or has been
    /// suspended (26). Nothing is the matter with what was sent, and only an update helps.
    pub fn is_about_the_app(&self) -> bool {
        matches!(
            self,
            Self::Refused {
                code: 10 | 13 | 26,
                ..
            }
        )
    }

    /// Worth sending again later. Last.fm asks for this for its own trouble (11, 16) and
    /// when it is asked too often (29).
    pub fn will_pass(&self) -> bool {
        match self {
            Self::Unreachable(_) => true,
            Self::Refused { code, .. } => matches!(code, 8 | 11 | 16 | 29),
            Self::Odd(status) => *status >= 500,
        }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "Couldn’t reach Last.fm. {reason}"),
            _ if self.is_about_the_app() => {
                f.write_str("Last.fm didn’t accept this copy of the app. Check for an update.")
            }
            Self::Refused { message, .. } => write!(f, "Last.fm said: {message}"),
            Self::Odd(status) => write!(
                f,
                "Last.fm answered in a way the app doesn’t understand ({status})."
            ),
        }
    }
}

impl From<Unreachable> for Fault {
    fn from(Unreachable(reason): Unreachable) -> Self {
        Self::Unreachable(reason)
    }
}

/// Last.fm's signature: every name and value in order of name, then the secret, hashed.
fn sign(pairs: &[(&str, String)], secret: &str) -> String {
    let mut pairs: Vec<_> = pairs.iter().collect();
    pairs.sort_by_key(|(name, _)| *name);
    let text: String = pairs
        .iter()
        .flat_map(|(name, value)| [*name, value.as_str()])
        .collect();
    format!("{:x}", md5::compute(text + secret))
}

/// A question anyone may ask.
async fn ask(method: &str, terms: &[(&str, String)]) -> Result<Value, Fault> {
    let mut pairs = vec![("method", method.to_owned()), ("api_key", KEY.to_owned())];
    pairs.extend(terms.iter().cloned());
    pairs.push(("format", "json".into()));
    understand(http::send(Request::get(format!("{API}?{}", http::query(&pairs)))).await?)
}

/// A call made in the app's name, and with a session in the person's.
async fn call(
    method: &str,
    terms: &[(&str, String)],
    session: Option<&str>,
) -> Result<Value, Fault> {
    let mut pairs = vec![("method", method.to_owned()), ("api_key", KEY.to_owned())];
    pairs.extend(session.map(|key| ("sk", key.to_owned())));
    pairs.extend(terms.iter().cloned());
    let signature = sign(&pairs, SECRET);
    // `format` is not part of what is signed.
    pairs.extend([("api_sig", signature), ("format", "json".into())]);
    understand(http::send(Request::post(API, &pairs)).await?)
}

/// An error can come with any status, so the body is looked at first.
fn understand(answer: http::Response) -> Result<Value, Fault> {
    let Ok(body) = serde_json::from_slice::<Value>(&answer.body) else {
        return Err(Fault::Odd(answer.status));
    };
    match number(&body["error"]) {
        Some(code) => Err(Fault::Refused {
            code,
            message: text(&body["message"]).unwrap_or_default(),
        }),
        None if (200..300).contains(&answer.status) => Ok(body),
        None => Err(Fault::Odd(answer.status)),
    }
}

/// Last.fm writes a number as a number in one place and as text in another.
fn number(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(Into::into)
}

/// Last.fm writes a list of one thing as the thing itself.
fn list(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        Value::Null | Value::String(_) => &[],
        one => std::slice::from_ref(one),
    }
}

/// The largest picture on offer.
fn picture(images: &Value) -> Option<String> {
    let images = list(images);
    ["mega", "extralarge", "large", "medium"]
        .iter()
        .filter_map(|size| images.iter().find(|image| image["size"] == *size))
        .filter_map(|image| text(&image["#text"]))
        .find(|url| !url.contains(NO_ARTWORK))
}

/// Whether this build can talk to Last.fm at all.
pub fn is_configured() -> bool {
    #[cfg(debug_assertions)]
    if crate::demo::is_on() {
        return true;
    }
    !KEY.is_empty() && !SECRET.is_empty()
}

// Signing in happens on last.fm: the app asks for a token, the person allows it in their
// browser, and the app swaps it for a session that lasts until they withdraw it. The app
// never sees a password.

pub async fn token() -> Result<String, Fault> {
    let answer = call("auth.getToken", &[], None).await?;
    text(&answer["token"]).ok_or(Fault::Odd(200))
}

/// The page where the person allows the app.
pub fn permission_page(token: &str) -> String {
    format!(
        "https://www.last.fm/api/auth/?{}",
        http::query(&[("api_key", KEY.into()), ("token", token.into())])
    )
}

/// The session's key, or `None` while the person has yet to allow the app.
pub async fn session(token: &str) -> Result<Option<String>, Fault> {
    match call("auth.getSession", &[("token", token.into())], None).await {
        Ok(answer) => text(&answer["session"]["key"])
            .ok_or(Fault::Odd(200))
            .map(Some),
        Err(fault) if fault.is_waiting() => Ok(None),
        Err(fault) => Err(fault),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub real_name: Option<String>,
    pub scrobbles: u32,
    /// When they joined, in Unix time.
    pub joined: Option<u64>,
    pub picture: Option<String>,
}

pub async fn profile(session: &str) -> Result<Profile, Fault> {
    let answer = call("user.getInfo", &[], Some(session)).await?;
    let user = &answer["user"];
    let joined = &user["registered"];
    Ok(Profile {
        name: text(&user["name"]).ok_or(Fault::Odd(200))?,
        real_name: text(&user["realname"]),
        scrobbles: number(&user["playcount"]).unwrap_or(0),
        joined: number(&joined["unixtime"])
            .or_else(|| number(&joined["#text"]))
            .map(u64::from),
        picture: picture(&user["image"]),
    })
}

/// A play, ready to send. The names are kept as they were when it was played, so that it
/// can wait for a connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Play {
    pub artist: String,
    pub track: String,
    pub album: String,
    pub album_artist: String,
    pub seconds: u32,
    /// When it began, in Unix time.
    pub began: u64,
}

pub async fn now_playing(play: &Play, session: &str) -> Result<(), Fault> {
    let mut terms = vec![
        ("artist", play.artist.clone()),
        ("track", play.track.clone()),
        ("album", play.album.clone()),
        ("duration", play.seconds.to_string()),
    ];
    if play.album_artist != play.artist {
        terms.push(("albumArtist", play.album_artist.clone()));
    }
    call("track.updateNowPlaying", &terms, Some(session))
        .await
        .map(drop)
}

/// Sends up to [`BATCH`] plays, and says which of them Last.fm took.
pub async fn scrobble(plays: &[Play], session: &str) -> Result<Vec<bool>, Fault> {
    let mut terms: Vec<(String, String)> = Vec::new();
    for (i, play) in plays.iter().take(BATCH).enumerate() {
        terms.push((format!("artist[{i}]"), play.artist.clone()));
        terms.push((format!("track[{i}]"), play.track.clone()));
        terms.push((format!("album[{i}]"), play.album.clone()));
        terms.push((format!("duration[{i}]"), play.seconds.to_string()));
        terms.push((format!("timestamp[{i}]"), play.began.to_string()));
        if play.album_artist != play.artist {
            terms.push((format!("albumArtist[{i}]"), play.album_artist.clone()));
        }
    }
    let terms: Vec<_> = terms
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let answer = call("track.scrobble", &terms, Some(session)).await?;
    Ok(taken(&answer["scrobbles"], plays.len()))
}

/// Which of the plays sent were taken. Each has a code for why it was not, and 0 if it was.
fn taken(answer: &Value, sent: usize) -> Vec<bool> {
    let each = list(&answer["scrobble"]);
    if each.len() == sent {
        let code = |play: &Value| number(&play["ignoredMessage"]["code"]);
        return each
            .iter()
            .map(|play| code(play).unwrap_or(0) == 0)
            .collect();
    }
    // It should say, but if it doesn't there is still the total.
    vec![number(&answer["@attr"]["accepted"]).unwrap_or(0) > 0; sent]
}

/// What Last.fm knows of an album: how long its tracks are, and a picture of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlbumInfo {
    pub lengths: Vec<(String, u32)>,
    pub picture: Option<String>,
}

pub async fn album(artist: &str, title: &str) -> Result<AlbumInfo, Fault> {
    let answer = ask(
        "album.getInfo",
        &[
            ("artist", artist.into()),
            ("album", title.into()),
            ("autocorrect", "1".into()),
        ],
    )
    .await?;
    let tracks = list(&answer["album"]["tracks"]["track"]).iter();
    let lengths = tracks
        .filter_map(|t| {
            Some((
                text(&t["name"])?,
                number(&t["duration"]).filter(|s| *s > 0)?,
            ))
        })
        .collect();
    Ok(AlbumInfo {
        lengths,
        picture: picture(&answer["album"]["image"]),
    })
}

/// A track's proper names, and the album it is on if Last.fm knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub seconds: Option<u32>,
}

pub async fn track(artist: &str, title: &str) -> Result<TrackInfo, Fault> {
    let answer = ask(
        "track.getInfo",
        &[
            ("artist", artist.into()),
            ("track", title.into()),
            ("autocorrect", "1".into()),
        ],
    )
    .await?;
    let track = &answer["track"];
    Ok(TrackInfo {
        title: text(&track["name"]).unwrap_or_else(|| title.into()),
        artist: text(&track["artist"]["name"]).unwrap_or_else(|| artist.into()),
        album: text(&track["album"]["title"]),
        // In milliseconds here, and in seconds everywhere else.
        seconds: number(&track["duration"])
            .map(|ms| ms / 1000)
            .filter(|seconds| *seconds > 0),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_track_that_is_turned_down_is_told_from_the_rest() {
        let play = |code: &str| json!({"track": {"#text": "x"}, "ignoredMessage": {"code": code, "#text": ""}});
        let several = json!({"@attr": {"accepted": 2, "ignored": 1}, "scrobble": [play("0"), play("1"), play("0")]});
        assert_eq!(taken(&several, 3), [true, false, true]);
        // One comes by itself and not in a list.
        assert_eq!(taken(&json!({"scrobble": play("3")}), 1), [false]);
        assert_eq!(taken(&json!({"@attr": {"accepted": 2}}), 2), [true, true]);
        assert_eq!(taken(&json!({}), 1), [false]);
    }

    fn answer(status: u16, body: Value) -> Result<Value, Fault> {
        understand(http::Response {
            status,
            body: body.to_string().into_bytes(),
        })
    }

    #[test]
    fn a_signature_is_in_order_of_name_and_ends_with_the_secret() {
        let signature = sign(
            &[
                ("method", "auth.getSession".into()),
                ("api_key", "k".into()),
                ("token", "t".into()),
            ],
            "secret",
        );
        assert_eq!(
            signature,
            format!(
                "{:x}",
                md5::compute("api_keykmethodauth.getSessiontokentsecret")
            )
        );
        // Batches are signed by the byte order of `artist[0]`, `artist[10]`, `artist[1]`.
        let batch = sign(
            &[
                ("a[1]", "x".into()),
                ("a[10]", "y".into()),
                ("a[0]", "z".into()),
            ],
            "",
        );
        assert_eq!(batch, format!("{:x}", md5::compute("a[0]za[10]ya[1]x")));
    }

    #[test]
    fn refusals_are_read_whatever_the_status() {
        for status in [200, 403] {
            let fault = answer(
                status,
                json!({"error": 9, "message": "Invalid session key"}),
            )
            .expect_err("a refusal");
            assert!(fault.is_signed_out() && !fault.will_pass(), "{fault:?}");
        }
        assert!(
            answer(200, json!({"error": 14, "message": "Unauthorized Token"}))
                .expect_err("a refusal")
                .is_waiting()
        );
        assert!(answer(503, json!({})).expect_err("trouble").will_pass());
        assert!(
            answer(200, json!({"error": "29", "message": "Rate limit"}))
                .expect_err("a refusal")
                .will_pass()
        );
        let page = understand(http::Response {
            status: 502,
            body: b"<html>".to_vec(),
        });
        assert_eq!(page, Err(Fault::Odd(502)));
    }

    #[test]
    fn one_thing_is_a_list_of_one() {
        assert_eq!(list(&json!([1, 2])).len(), 2);
        assert_eq!(list(&json!({"name": "Only"})).len(), 1);
        assert_eq!(list(&json!("")).len(), 0);
        assert_eq!(list(&Value::Null).len(), 0);
    }

    #[test]
    fn the_largest_real_picture_is_chosen() {
        let images = json!([{"size": "large", "#text": "l.png"}, {"size": "extralarge", "#text": "xl.png"}, {"size": "mega", "#text": ""}]);
        assert_eq!(picture(&images).as_deref(), Some("xl.png"));
        assert_eq!(
            picture(&json!([{"size": "mega", "#text": format!("https://x/{NO_ARTWORK}.png")}])),
            None
        );
    }
}
