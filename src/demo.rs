//! Discogs and Last.fm as they might be, for tests, for screenshots, and for trying the app
//! without an account. The records are made up. Only development builds have this.
//!
//! `VINYL_DEMO=1 cargo run` starts the app with it.

use std::cell::RefCell;
use std::time::Duration;

use futures::channel::oneshot;
use serde_json::{Value, json};

use crate::apple::{Fault, Heard};
use crate::http::{Answer, Request, Response, Unreachable};

#[derive(Default)]
struct Demo {
    on: bool,
    /// Whether the app finds a session when it starts.
    signed_in: bool,
    /// It is the app itself that is running, and not a test of it.
    watched: bool,
    offline: bool,
    /// What comes of listening, if it isn't a record.
    unheard: Option<Fault>,
    /// Whether pictures are a long time coming, and what waits for them.
    slow: bool,
    waiting: Vec<oneshot::Sender<()>>,
    /// How many of the next pictures don't get through.
    dropped: usize,
    /// The person has withdrawn the app's permission.
    withdrawn: bool,
    /// Last.fm has suspended the app's key.
    suspended: bool,
    /// Times the app has asked for a session. The first is always too soon.
    asked: u32,
    /// How far the clock has been moved on.
    ahead: Duration,
    sent: Vec<Request>,
}

thread_local! {
    // Requests are made on the main thread, and each test has one of its own.
    static DEMO: RefCell<Demo> = RefCell::default();
}

pub fn start() {
    DEMO.with_borrow_mut(|demo| {
        *demo = Demo {
            on: true,
            ..Demo::default()
        }
    });
}

/// Starts the demo if `VINYL_DEMO` says so: signed in, or with `signed-out`, not.
pub fn start_if_asked() {
    if let Some(how) = std::env::var_os("VINYL_DEMO") {
        start();
        DEMO.with_borrow_mut(|demo| (demo.signed_in, demo.watched) = (how != "signed-out", true));
    }
}

pub fn sign_in() {
    DEMO.with_borrow_mut(|demo| demo.signed_in = true);
}

/// The Last.fm session, as though it had been kept from last time.
pub fn session() -> Option<String> {
    DEMO.with_borrow(|demo| demo.signed_in)
        .then(|| "demo-session".into())
}

pub fn is_on() -> bool {
    DEMO.with_borrow(|demo| demo.on)
}

pub fn set_offline(offline: bool) {
    DEMO.with_borrow_mut(|demo| demo.offline = offline);
}

/// Has pictures not come until this is called again without it.
pub fn set_slow(slow: bool) {
    DEMO.with_borrow_mut(|demo| {
        demo.slow = slow;
        if !slow {
            demo.waiting.clear();
        }
    });
}

/// Has the next few requests for pictures come to nothing.
pub fn drop_pictures(count: usize) {
    DEMO.with_borrow_mut(|demo| demo.dropped = count);
}

/// Waits for as long as this takes to come.
pub async fn wait_for(request: &Request) {
    let slow = DEMO.with_borrow_mut(|demo| {
        (demo.slow && request.url.starts_with("https://demo.invalid/cover/")).then(|| {
            let (done, come) = oneshot::channel();
            demo.waiting.push(done);
            come
        })
    });
    if let Some(come) = slow {
        // Dropping the other end is what answers it.
        let _ = come.await;
    }
}

/// Moves the clock on, so that nobody has to sit through a record.
pub fn pass(time: Duration) {
    DEMO.with_borrow_mut(|demo| demo.ahead += time);
}

pub fn ahead() -> Duration {
    DEMO.with_borrow(|demo| demo.ahead)
}

pub fn suspend_key() {
    DEMO.with_borrow_mut(|demo| demo.suspended = true);
}

pub fn withdraw_permission() {
    DEMO.with_borrow_mut(|demo| demo.withdrawn = true);
}

/// The forms posted to Last.fm for this method, decoded.
pub fn calls(method: &str) -> Vec<String> {
    let method = format!("method={method}&");
    let forms = DEMO.with_borrow(|demo| {
        demo.sent
            .iter()
            .filter_map(|r| r.form.clone())
            .collect::<Vec<_>>()
    });
    forms
        .into_iter()
        .filter(|form| form.contains(&method))
        .map(|form| {
            form.replace("%20", " ")
                .replace("%5B", "[")
                .replace("%5D", "]")
        })
        .collect()
}

/// Has listening come to nothing from now on, and for this reason.
pub fn hear_nothing(why: Fault) {
    DEMO.with_borrow_mut(|demo| demo.unheard = Some(why));
}

/// Listens, which takes a while when somebody is watching.
pub async fn heard() -> Result<Heard, Fault> {
    if DEMO.with_borrow(|demo| demo.watched) {
        let (done, heard) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            drop(done);
        });
        let _ = heard.await;
    }
    match DEMO.with_borrow(|demo| demo.unheard.clone()) {
        Some(why) => Err(why),
        None => Ok(Heard {
            title: "Low Tide, High Street (2019 Remaster)".into(),
            artist: "Marlowe & the Night Buses".into(),
            page: Some("https://music.apple.com/demo".into()),
        }),
    }
}

/// Something with a beat, for the page that listens.
pub fn loudness() -> f32 {
    thread_local! {
        static BEAT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    let frame = BEAT.replace(BEAT.get().wrapping_add(1)) as f32;
    // Four beats in two seconds at 30 frames in each, and what goes on between them.
    let beat = 1. - (frame / 15.).fract();
    let between = (frame * 0.9).sin() * (frame * 0.37).sin();
    (0.18 + 0.5 * beat.powi(3) + 0.25 * between.abs()).clamp(0., 1.)
}

pub fn answer(request: &Request) -> Option<Answer> {
    DEMO.with_borrow_mut(|demo| {
        if !demo.on {
            return None;
        }
        demo.sent.push(request.clone());
        if demo.offline {
            return Some(Err(Unreachable(
                "The Internet connection appears to be offline.".into(),
            )));
        }
        let url = request.url.as_str();
        if let Some(number) = url.strip_prefix("https://demo.invalid/cover/") {
            if demo.dropped > 0 {
                demo.dropped -= 1;
                return Some(Err(Unreachable("The network connection was lost.".into())));
            }
            return Some(Ok(Response {
                status: 200,
                body: cover(number.parse().unwrap_or(0)),
            }));
        }
        let (status, body) = if url.contains("discogs.com") {
            discogs(url)
        } else {
            demo.last_fm(request)
        };
        Some(Ok(Response {
            status,
            body: body.to_string().into_bytes(),
        }))
    })
}

fn discogs(url: &str) -> (u16, Value) {
    let number = |after: &str| {
        url.split_once(after)
            .and_then(|(_, id)| id.parse::<u64>().ok())
    };
    if url.contains("/database/search") {
        if url.contains("nothing") {
            return (200, json!({"results": []}));
        }
        let hit = |id: u64, title: &str, year: &str, format: Value, country: &str, label: &str| {
            json!({"id": id, "title": title, "year": year, "format": format, "country": country, "label": [label],
                   "thumb": format!("https://demo.invalid/cover/{id}")})
        };
        let marlowe = "Marlowe & the Night Buses - Last Orders at the Lido";
        return (
            200,
            json!({"results": [
                hit(100_001, marlowe, "1978", json!(["Vinyl", "LP", "Album", "Gatefold"]), "UK", "Tramline"),
                hit(100_002, "Marlowe & die Nachtbusse - Letzte Runde im Freibad", "1978", json!(["Vinyl", "LP", "Album"]), "Germany", "Tramline"),
                hit(100_003, marlowe, "2019", json!(["Vinyl", "LP", "Album", "Reissue", "180 Gram"]), "Europe", "Second Pressing"),
                hit(100_004, "Marlowe & the Night Buses - Low Tide, High Street", "1978", json!(["Vinyl", "7\"", "Single"]), "UK", "Tramline"),
                hit(100_005, "Odile Marchetti - Glass Weather", "1983", json!(["Vinyl", "LP", "Album"]), "France", "Disques Azur"),
                hit(100_006, "The Paper Kites Club - Kitchen Disco", "1981", json!(["Vinyl", "12\"", "45 RPM"]), "US", "Formica"),
                {"id": 100_007, "title": "Not Vinyl", "format": ["CD"]},
            ]}),
        );
    }
    if url.contains("/versions?") {
        return (
            200,
            json!({"versions": [{"id": CD, "title": "Last Orders at the Lido"}]}),
        );
    }
    if number("/masters/").is_some() {
        return (200, json!({"id": 1, "main_release": 100_001}));
    }
    match number("/releases/") {
        Some(id @ 100_001..=100_006) => (200, release(id)),
        Some(CD) => (
            200,
            json!({"id": CD, "title": "Last Orders at the Lido", "tracklist": [
                {"position": "2", "title": "Number 38", "duration": "9:59"},
                {"position": "4", "title": "Chlorine", "duration": "3:34"}]}),
        ),
        _ => (404, json!({"message": "Release not found."})),
    }
}

/// The same album on CD, with a length the record leaves out. Last.fm's album has another,
/// and its track the last.
const CD: u64 = 100_011;
/// The picture of whoever is signed in.
const LISTENER: u64 = 7;

fn release(id: u64) -> Value {
    let track = |position: &str, title: &str, duration: &str| json!({"position": position, "type_": "track", "title": title, "duration": duration});
    let heading =
        |title: &str| json!({"position": "", "type_": "heading", "title": title, "duration": ""});
    let marlowe = "Marlowe & the Night Buses (2)";
    let (title, artist, year, tracks) = match id {
        100_002 => (
            "Letzte Runde im Freibad",
            "Marlowe & die Nachtbusse",
            1978,
            vec![
                track("A1", "Ebbe in der Hauptstraße", "4:15"),
                track("A2", "Nummer 38", "3:31"),
                track("A3", "Die Tochter des Laternenanzünders", "5:52"),
                track("A4", "Chlor", "3:36"),
                track("B1", "Letzte Runde im Freibad", "7:04"),
                track("B2", "Der Liegestuhlwärter", "2:55"),
                track("B3", "Postkarte von der Endstation", "4:26"),
                track("B4", "Licht aus am Pier", "4:41"),
            ],
        ),
        100_004 => (
            "Low Tide, High Street",
            marlowe,
            1978,
            vec![
                track("A", "Low Tide, High Street", "3:38"),
                track("B", "The Last Tram Home", "2:56"),
            ],
        ),
        100_005 => (
            "Glass Weather",
            "Odile Marchetti",
            1983,
            vec![
                track("A1", "Glass Weather", "5:04"),
                track("A2", "Pink Taxi", "3:41"),
                track("A3", "Four Floors Up", "4:22"),
                track("A4", "Condensation", "3:09"),
                track("B1", "The Other Umbrella", "4:47"),
                track("B2", "Vitrine", "3:33"),
                track("B3", "Hotel Stationery", "5:18"),
                track("B4", "Clearing from the West", "6:02"),
            ],
        ),
        100_006 => (
            "Kitchen Disco",
            "The Paper Kites Club",
            1981,
            vec![
                track("A", "Kitchen Disco", "7:14"),
                track("B1", "Mind the Lino", "5:26"),
                track("B2", "Kitchen Disco (Washing Up Version)", "6:08"),
            ],
        ),
        _ => (
            "Last Orders at the Lido",
            marlowe,
            1978,
            vec![
                heading("Side One"),
                track("A1", "Low Tide, High Street", "4:12"),
                track("A2", "Number 38", "3:27"),
                track("A3", "The Lamplighter’s Daughter", "5:46"),
                track("A4", "Chlorine", ""),
                heading("Side Two"),
                track("B1", "Last Orders at the Lido", "6:58"),
                track("B2", "Deckchair Attendant", "2:51"),
                track("B3", "A Postcard from the Terminus", ""),
                track("B4", "Lights Out on the Pier", ""),
            ],
        ),
    };
    json!({
        "id": id, "master_id": 1, "title": title, "year": year,
        "uri": format!("https://www.discogs.com/release/{id}"),
        "artists": [{"name": artist}],
        "images": [{"type": "primary", "uri": format!("https://demo.invalid/cover/{id}")}],
        "tracklist": tracks,
    })
}

impl Demo {
    fn last_fm(&mut self, request: &Request) -> (u16, Value) {
        let terms = request
            .form
            .as_deref()
            .or_else(|| request.url.split_once('?').map(|(_, query)| query))
            .unwrap_or_default();
        let method = terms
            .split('&')
            .find_map(|term| term.strip_prefix("method="))
            .unwrap_or_default();
        if self.suspended {
            return (
                403,
                json!({"error": 26, "message": "API Key Suspended - This application is not allowed to make requests to the web services"}),
            );
        }
        if self.withdrawn && terms.contains("&sk=") {
            return (
                403,
                json!({"error": 9, "message": "Invalid session key - Please re-authenticate"}),
            );
        }
        let body = match method {
            "auth.getToken" => json!({"token": "demo-token"}),
            "auth.getSession" => {
                self.asked += 1;
                if self.asked == 1 {
                    return (
                        403,
                        json!({"error": 14, "message": "Unauthorized Token - This token has not been authorized"}),
                    );
                }
                json!({"session": {"name": "night_bus", "key": "demo-session", "subscriber": 0}})
            }
            "user.getInfo" => json!({"user": {
                "name": "night_bus", "realname": "Sam Marlowe", "playcount": "48213",
                "registered": {"unixtime": "1164844800", "#text": 1164844800},
                "image": [{"size": "large", "#text": format!("https://demo.invalid/cover/{LISTENER}")}]}}),
            "track.scrobble" => {
                let count = terms.matches("&timestamp").count();
                json!({"scrobbles": {
                    "@attr": {"accepted": count, "ignored": 0},
                    "scrobble": vec![json!({"ignoredMessage": {"code": "0", "#text": ""}}); count]}})
            }
            "track.updateNowPlaying" => json!({"nowplaying": {}}),
            // It only knows the one album. The others' sleeves come from Discogs.
            "album.getInfo" if !terms.contains("Last%20Orders") => {
                return (400, json!({"error": 6, "message": "Album not found"}));
            }
            "album.getInfo" => json!({"album": {
                "name": "Last Orders at the Lido", "artist": "Marlowe & the Night Buses",
                "image": [{"size": "mega", "#text": "https://demo.invalid/cover/100001"}],
                "tracks": {"track": [{"name": "Chlorine", "duration": 1}, {"name": "A Postcard from the Terminus", "duration": 263}]}}}),
            "track.getInfo" => json!({"track": {
                "name": "Low Tide, High Street", "duration": "279000",
                "artist": {"name": "Marlowe & the Night Buses"},
                "album": {"title": "Last Orders at the Lido", "artist": "Marlowe & the Night Buses"}}}),
            _ => return (400, json!({"error": 3, "message": "Invalid Method"})),
        };
        (200, body)
    }
}

/// The sleeves, in `assets/demo`. The photographs were generated for this, and the type set
/// on them, so there is nobody's artwork to clear.
///
/// `VINYL_COVER` puts a picture of your own on every record instead, to see how the window
/// looks in its colours.
fn cover(number: u64) -> Vec<u8> {
    if let Some(picture) = std::env::var_os("VINYL_COVER") {
        return std::fs::read(picture).expect("VINYL_COVER can be read");
    }
    let picture: &[u8] = match number {
        100_002 => include_bytes!("../assets/demo/nachtbusse.jpg"),
        100_003 => include_bytes!("../assets/demo/reissue.jpg"),
        100_004 => include_bytes!("../assets/demo/tide.jpg"),
        100_005 => include_bytes!("../assets/demo/glass.jpg"),
        100_006 => include_bytes!("../assets/demo/disco.jpg"),
        LISTENER => include_bytes!("../assets/demo/listener.jpg"),
        _ => include_bytes!("../assets/demo/lido.jpg"),
    };
    picture.to_vec()
}
