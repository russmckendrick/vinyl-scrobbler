//! Vinyl Scrobbler: put a record on, and tell Last.fm what you are listening to.
//!
//! - [`album`]: albums and tracks, and what a Discogs release says about them.
//! - [`deck`]: which track is playing, for how long, and when it counts as a scrobble.
//! - [`discogs`], [`lastfm`], [`apple`]: the services, over [`http`].
//! - [`artwork`]: sleeves, decoded off the main thread.
//! - [`player`]: ties those together. The one place with any state worth keeping.
//! - [`settings`]: what is remembered between runs.
//! - [`shell`], [`tray`]: the window's comings and goings, and the menu bar icon.
//! - [`ui`]: what is in the window. [`assets`]: the pictures it is drawn with.
//! - `demo`: the services as they might be, for development builds.

pub mod album;
pub mod apple;
pub mod artwork;
pub mod assets;
pub mod deck;
#[cfg(debug_assertions)]
pub mod demo;
pub mod discogs;
pub mod http;
pub mod lastfm;
pub mod player;
pub mod settings;
pub mod shell;
pub mod tray;
pub mod ui;

use gpui_kit::{ActivationPolicy, App, QuitMode};

/// Runs the app until it is quit.
pub fn run() {
    use std::io::IsTerminal as _;

    use tracing_subscriber::EnvFilter;
    // The Kit asks for a font that can't be there, to know what a missing one looks like, and
    // GPUI warns about it every time.
    let usual = "warn,gpui::text_system=error,vinyl_scrobbler=info";
    let wanted = EnvFilter::try_from_env("VINYL_LOG").unwrap_or_else(|_| EnvFilter::new(usual));
    tracing_subscriber::fmt()
        .with_env_filter(wanted)
        // Xcode's console shows the codes for colours as they are.
        .with_ansi(std::io::stderr().is_terminal())
        .with_writer(std::io::stderr)
        .init();

    #[cfg(debug_assertions)]
    demo::start_if_asked();
    #[cfg(debug_assertions)]
    let real = !demo::is_on();
    #[cfg(not(debug_assertions))]
    let real = true;

    let app = gpui_kit::application()
        .with_assets(assets::AppAssets)
        .with_quit_mode(QuitMode::Explicit);
    app.on_reopen(shell::reopen);
    app.run(move |cx| {
        // It lives in the menu bar and has no icon in the Dock.
        cx.set_activation_policy(ActivationPolicy::Accessory);
        begin(real, cx);
        if let Err(error) = shell::start(true, cx) {
            tracing::error!("the app could not start: {error:#}");
            cx.quit();
        }
    });
}

/// What has to be in place before a window can open.
pub fn begin(on_disk: bool, cx: &mut App) {
    gpui_kit::init(cx);
    settings::init(on_disk, cx);
    ui::look::apply(cx);
    ui::init(cx);
}
