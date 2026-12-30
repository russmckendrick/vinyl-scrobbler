//! Apple Music and Shazam, which only Swift can reach: the Rust half of
//! `native/AppleServices.swift`.

use std::ffi::{CStr, CString, c_char, c_void};

use futures::channel::oneshot;
use serde::Deserialize;

type Reply = extern "C" fn(context: *mut c_void, status: i32, text: *const c_char);

unsafe extern "C" {
    fn vs_apple_music_artwork(
        artist: *const c_char,
        album: *const c_char,
        edge: i32,
        context: *mut c_void,
        reply: Reply,
    );
    fn vs_listen(seconds: f64, context: *mut c_void, reply: Reply);
    fn vs_stop_listening();
    fn vs_loudness() -> f32;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The service worked and has nothing to offer.
    NothingFound(String),
    /// The person has not given the app permission.
    Denied(String),
    Failed(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::NothingFound(text) | Self::Denied(text) | Self::Failed(text)) = self;
        f.write_str(text)
    }
}

type Answer = Result<String, Fault>;

/// Takes the one answer to a question, on whichever thread Swift gives it.
extern "C" fn reply(context: *mut c_void, status: i32, text: *const c_char) {
    // SAFETY: `question` made this pointer with `Box::into_raw`, and Swift gives it back
    // exactly once.
    let sender = unsafe { Box::from_raw(context.cast::<oneshot::Sender<Answer>>()) };
    // SAFETY: Swift passes a string that ends in a nul and lasts for this call.
    let text = unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned();
    let answer = match status {
        0 => Ok(text),
        2 => Err(Fault::NothingFound(text)),
        3 => Err(Fault::Denied(text)),
        _ => Err(Fault::Failed(text)),
    };
    // Whoever asked may have stopped waiting.
    let _ = sender.send(answer);
}

fn question() -> (*mut c_void, oneshot::Receiver<Answer>) {
    let (sender, receiver) = oneshot::channel::<Answer>();
    (Box::into_raw(Box::new(sender)).cast(), receiver)
}

async fn answered<T: for<'a> Deserialize<'a>>(
    answer: oneshot::Receiver<Answer>,
) -> Result<T, Fault> {
    let json = answer
        .await
        .map_err(|_| Fault::Failed("No answer".into()))??;
    serde_json::from_str(&json).map_err(|error| Fault::Failed(error.to_string()))
}

/// The address of an album's artwork in the Apple Music catalogue, no larger than `edge`.
/// The first time, macOS asks the person whether the app may use Apple Music.
pub async fn artwork(artist: &str, album: &str, edge: i32) -> Result<String, Fault> {
    #[derive(Deserialize)]
    struct Found {
        url: String,
    }
    #[cfg(debug_assertions)]
    if crate::demo::is_on() {
        return Err(Fault::NothingFound("Not in the demo".into()));
    }
    // Nothing on a record has a nul in its name.
    let words = |text: &str| CString::new(text.replace('\0', "")).unwrap_or_default();
    let (artist, album) = (words(artist), words(album));
    let (context, answer) = question();
    // SAFETY: Swift copies both strings before it returns, and answers `context` once.
    unsafe { vs_apple_music_artwork(artist.as_ptr(), album.as_ptr(), edge, context, reply) };
    answered::<Found>(answer).await.map(|found| found.url)
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Heard {
    pub title: String,
    pub artist: String,
    /// The song on Apple Music, if it is there. Apple asks for a link to it wherever what
    /// Shazam says is shown.
    #[serde(default)]
    pub page: Option<String>,
}

/// Listens through the microphone until Shazam knows the track or the time is up. The
/// first time, macOS asks the person whether the app may use the microphone.
pub async fn listen(seconds: f64) -> Result<Heard, Fault> {
    #[cfg(debug_assertions)]
    if crate::demo::is_on() {
        return crate::demo::heard().await;
    }
    let (context, answer) = question();
    // SAFETY: Swift answers `context` once.
    unsafe { vs_listen(seconds, context, reply) };
    answered(answer).await
}

/// How loud it is at the microphone while it is being listened to, from 0 to 1.
pub fn loudness() -> f32 {
    /// In decibels below the loudest it can hear: a quiet room, and a loud one.
    const QUIET: f32 = -55.;
    const LOUD: f32 = -8.;
    #[cfg(debug_assertions)]
    if crate::demo::is_on() {
        return crate::demo::loudness();
    }
    // SAFETY: takes nothing and may be called at any time.
    let decibels = unsafe { vs_loudness() };
    ((decibels - QUIET) / (LOUD - QUIET)).clamp(0., 1.)
}

pub fn stop_listening() {
    // SAFETY: takes nothing and may be called at any time.
    unsafe { vs_stop_listening() };
}
