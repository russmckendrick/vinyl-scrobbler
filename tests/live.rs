//! The real Discogs and Last.fm, with the credentials in `secrets.env`. Only looks things
//! up: nothing is scrobbled and nobody is signed in. Not part of the usual checks.
//!
//! ```sh
//! cargo test --test live -- --ignored --nocapture --test-threads 1
//! ```

use futures::executor::block_on;
use vinyl_scrobbler::album::{Album, Length, side};
use vinyl_scrobbler::discogs::{self, Hit, Wanted};
use vinyl_scrobbler::http::{self, Request};
use vinyl_scrobbler::lastfm;
use vinyl_scrobbler::player::{Found, find};

fn hits(input: &str) -> Vec<Hit> {
    let wanted = Wanted::read(input).expect("something to look for");
    match block_on(find(wanted)).unwrap_or_else(|fault| panic!("{input}: {fault}")) {
        Found::Several(hits) => hits,
        Found::Album(_) => panic!("{input} went straight to a release"),
    }
}

/// Asks for missing lengths in the order the app does.
fn learn(album: &mut Album) {
    let lacking = |album: &Album| {
        album
            .tracks
            .iter()
            .any(|track| track.length == Length::Assumed)
    };
    if let Some(master) = album.master.filter(|_| lacking(album)) {
        for id in block_on(discogs::cds(master)).expect("the CDs") {
            if lacking(album) {
                album.learn_lengths(
                    &block_on(discogs::release(id)).expect("a CD").lengths(),
                    Length::Discogs,
                );
            }
        }
    }
    if lacking(album) {
        let info = block_on(lastfm::album(&album.artist, &album.title)).unwrap_or_default();
        album.learn_lengths(&info.lengths, Length::LastFm);
    }
    for track in album
        .tracks
        .iter_mut()
        .filter(|track| track.length == Length::Assumed)
    {
        if let Ok(Some(seconds)) =
            block_on(lastfm::track(&track.artist, &track.title)).map(|info| info.seconds)
        {
            track.length = Length::LastFm(seconds);
        }
    }
}

fn describe(album: &Album) {
    println!(
        "\n{} — {} ({:?}), {} tracks",
        album.artist,
        album.title,
        album.year,
        album.tracks.len()
    );
    let mut last = None;
    for track in &album.tracks {
        let on = side(&track.position);
        if on != last {
            println!("  {}", on.as_deref().unwrap_or("(no side)"));
            last = on;
        }
        let by = if track.artist == album.artist {
            String::new()
        } else {
            format!("  [{}]", track.artist)
        };
        println!(
            "    {:<5} {:<48} {}{by}",
            track.position,
            track.title,
            track.length.label()
        );
    }
}

fn is_a_picture(url: &str) -> (u32, u32) {
    let answer =
        block_on(http::send(Request::get(url))).unwrap_or_else(|gone| panic!("{url}: {}", gone.0));
    assert_eq!(answer.status, 200, "{url}");
    let picture =
        image::load_from_memory(&answer.body).unwrap_or_else(|error| panic!("{url}: {error}"));
    (picture.width(), picture.height())
}

/// Searches that version 1 got wrong are among these.
#[test]
#[ignore = "uses the network"]
fn discogs_finds_what_is_asked_for() {
    for (input, expected) in [
        ("Fleetwood Mac - Rumours", "rumours"),
        ("AC/DC - Back In Black", "back in black"),
        ("1999", "1999"),
        ("Jay-Z - The Blueprint", "blueprint"),
        ("Rumours", "rumours"),
        ("Björk - Homogenic", "homogenic"),
    ] {
        let hits = hits(input);
        let first = hits
            .first()
            .unwrap_or_else(|| panic!("nothing for {input}"));
        println!(
            "{input:<26} {:>3} hits, first: {} | {}",
            hits.len(),
            first.title,
            first.details()
        );
        assert!(
            hits.iter()
                .take(5)
                .any(|hit| hit.title.to_lowercase().contains(expected)),
            "{input}"
        );
        assert!(
            hits.iter()
                .all(|hit| hit.format.iter().any(|format| format == "Vinyl")),
            "{input}"
        );
    }
    let hits = hits("Fleetwood Mac - Rumours");
    let thumb = hits
        .iter()
        .find_map(|hit| hit.thumb.clone())
        .expect("a thumbnail");
    println!("a thumbnail is {:?}", is_a_picture(&thumb));
}

#[test]
#[ignore = "uses the network"]
fn releases_of_every_shape_become_albums() {
    // A plain LP, a double, a compilation, a 12", and one with a suite on it.
    for input in [
        "Fleetwood Mac - Rumours",
        "Pink Floyd - The Wall",
        "Various - Now That's What I Call Music",
        "New Order - Blue Monday",
        "Pink Floyd - Wish You Were Here",
    ] {
        let id = hits(input)
            .first()
            .unwrap_or_else(|| panic!("nothing for {input}"))
            .id;
        let mut album =
            block_on(discogs::release(id)).unwrap_or_else(|fault| panic!("{input}, {id}: {fault}"));
        learn(&mut album);
        describe(&album);
        assert!(!album.tracks.is_empty(), "{input}, {id}");
        assert!(
            album
                .tracks
                .iter()
                .all(|track| !track.title.is_empty() && !track.artist.is_empty()),
            "{input}, {id}"
        );
        assert!(
            album.tracks.iter().all(|track| track.artist != "Various"),
            "{input}, {id}"
        );
        if let Some(cover) = &album.cover {
            println!("  cover {:?}", is_a_picture(cover));
        }
    }
    // An address of a master goes to its main release.
    let Ok(Found::Album(mut album)) = block_on(find(Wanted::Master(10_362))) else {
        panic!("no master")
    };
    learn(&mut album);
    describe(&album);
}

#[test]
#[ignore = "uses the network"]
fn last_fm_knows_lengths_pictures_and_albums() {
    let info = block_on(lastfm::album("Fleetwood Mac", "Rumours")).expect("an album");
    println!(
        "{} lengths, such as {:?}",
        info.lengths.len(),
        info.lengths.first()
    );
    assert!(info.lengths.len() >= 10);
    println!(
        "the picture is {:?}",
        is_a_picture(&info.picture.expect("a picture"))
    );

    let hit = hits("Fleetwood Mac - Rumours").remove(0);
    let mut album = block_on(discogs::release(hit.id)).expect("a release");
    let unknown = |album: &Album| {
        album
            .tracks
            .iter()
            .filter(|track| track.length == Length::Assumed)
            .count()
    };
    let before = unknown(&album);
    album.learn_lengths(&info.lengths, Length::LastFm);
    println!(
        "{} of {} tracks had no length; now {}",
        before,
        album.tracks.len(),
        unknown(&album)
    );

    let track = block_on(lastfm::track("Fleetwood Mac", "Dreams")).expect("a track");
    println!("Dreams is on {:?}", track.album);
    assert_eq!(track.artist, "Fleetwood Mac");
}

/// Last.fm gives out a token only if the call is signed with the right secret, and no
/// session for it until somebody allows the app.
#[test]
#[ignore = "uses the network"]
fn last_fm_takes_the_signature() {
    let token = block_on(lastfm::token()).expect("a token");
    assert!(!token.is_empty());
    assert_eq!(block_on(lastfm::session(&token)), Ok(None));
    println!("signed calls are accepted, and it waits to be allowed");
}
