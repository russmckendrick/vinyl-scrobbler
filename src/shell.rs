//! The app around the player: one window that comes and goes, the menu bar icon, and the
//! shortcuts that work in both.

use anyhow::Result;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Global, KeyBinding, Menu,
    MenuItem, OsAction, Pixels, Task, TitlebarOptions, WeakEntity, WindowBounds, WindowOptions,
    actions, point, px, size,
};

use crate::player::{Player, PlayerEvent};
use crate::tray::{Choice, Status, Tray};
use crate::ui::{Page, PlayerWindow};

actions!(
    vinyl,
    [
        About,
        CloseWindow,
        Listen,
        LoadAlbum,
        NextTrack,
        OpenSettings,
        PreviousTrack,
        Quit,
        TogglePlay
    ]
);

pub const SIZE: (f32, f32) = (460., 800.);
pub const SMALLEST: (f32, f32) = (420., 660.);

pub struct Shell {
    player: Entity<Player>,
    /// `None` in tests, which leave the menu bar alone.
    tray: Option<Tray>,
    window: Option<(AnyWindowHandle, WeakEntity<PlayerWindow>)>,
    opening: Option<Task<()>>,
    /// Where the window was when it was last closed.
    bounds: Option<Bounds<Pixels>>,
}

struct Main(Entity<Shell>);

impl Global for Main {}

/// Starts the app: the player, the menu bar icon, the shortcuts and the window.
pub fn start(with_tray: bool, cx: &mut App) -> Result<Entity<Shell>> {
    let player = cx.new(Player::new);
    let (choose, choices) = async_channel::unbounded();
    let tray = with_tray.then(|| Tray::new(choose)).transpose()?;

    let shell = cx.new(|cx| {
        cx.observe(&player, |shell: &mut Shell, _, cx| shell.show_status(cx))
            .detach();
        cx.subscribe(&player, |shell, _, event, cx| match event {
            PlayerEvent::NeedsAccount => shell.open(Page::Settings, cx),
        })
        .detach();
        Shell {
            player,
            tray,
            window: None,
            opening: None,
            bounds: None,
        }
    });
    let chosen = shell.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(choice) = choices.recv().await {
            if chosen
                .update(cx, |shell, cx| shell.choose(choice, cx))
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
    cx.set_global(Main(shell.clone()));
    bind(cx);
    shell.update(cx, |shell, cx| shell.open(Page::Player, cx));
    Ok(shell)
}

fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("space", TogglePlay, Some("Player")),
        KeyBinding::new("cmd-right", NextTrack, Some("Player")),
        KeyBinding::new("cmd-left", PreviousTrack, Some("Player")),
        KeyBinding::new("cmd-l", LoadAlbum, None),
        KeyBinding::new("cmd-f", LoadAlbum, None),
        KeyBinding::new("cmd-shift-l", Listen, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    fn on(choice: Choice, cx: &mut App) {
        let shell = cx.global::<Main>().0.clone();
        // An action can arrive in the middle of drawing the window it is about.
        cx.defer(move |cx| shell.update(cx, |shell, cx| shell.choose(choice, cx)));
    }
    cx.on_action(|_: &TogglePlay, cx| on(Choice::Toggle, cx));
    cx.on_action(|_: &NextTrack, cx| on(Choice::Next, cx));
    cx.on_action(|_: &PreviousTrack, cx| {
        let player = cx.global::<Main>().0.read(cx).player.clone();
        player.update(cx, |player, cx| player.previous(cx));
    });
    cx.on_action(|_: &LoadAlbum, cx| on(Choice::LoadAlbum, cx));
    cx.on_action(|_: &Listen, cx| on(Choice::Listen, cx));
    cx.on_action(|_: &OpenSettings, cx| on(Choice::Settings, cx));
    cx.on_action(|_: &About, cx| on(Choice::About, cx));
    cx.on_action(|_: &CloseWindow, cx| on(Choice::Window, cx));
    cx.on_action(|_: &Quit, cx| on(Choice::Quit, cx));

    use gpui_kit::component::input;
    let menu = |name: &'static str, items| Menu {
        name: name.into(),
        items,
        disabled: false,
    };
    cx.set_menus([
        menu(
            "Vinyl Scrobbler",
            vec![
                MenuItem::action("About Vinyl Scrobbler", About),
                MenuItem::separator(),
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::action("Quit Vinyl Scrobbler", Quit),
            ],
        ),
        menu(
            "File",
            vec![
                MenuItem::action("Load Album…", LoadAlbum),
                MenuItem::action("Listen…", Listen),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            ],
        ),
        menu(
            "Playback",
            vec![
                MenuItem::action("Play or Pause", TogglePlay),
                MenuItem::action("Next Track", NextTrack),
                MenuItem::action("Previous Track", PreviousTrack),
            ],
        ),
    ]);
}

/// Brings the player back, for when the app is opened while it is already running.
pub fn reopen(cx: &mut App) {
    if let Some(Main(shell)) = cx.try_global::<Main>() {
        shell
            .clone()
            .update(cx, |shell, cx| shell.open(Page::Player, cx));
    }
}

/// Whether Reduce Motion is on in System Settings, which GPUI leaves to the app to look up.
fn wants_less_motion() -> bool {
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{class, msg_send};

    // SAFETY: both are public, take nothing, and give back what is written here.
    unsafe {
        let workspace: Retained<NSObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![&workspace, accessibilityDisplayShouldReduceMotion]
    }
}

fn options(bounds: Option<Bounds<Pixels>>, cx: &App) -> WindowOptions {
    // Only where it can still be seen: a display may have gone since.
    let bounds = bounds.filter(|b| {
        cx.displays()
            .iter()
            .any(|display| display.bounds().contains(&b.center()))
    });
    let bounds = bounds.unwrap_or_else(|| Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(SMALLEST.0), px(SMALLEST.1))),
        titlebar: Some(TitlebarOptions {
            title: Some("Vinyl Scrobbler".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(16.))),
        }),
        ..WindowOptions::default()
    }
}

impl Shell {
    pub fn player(&self) -> &Entity<Player> {
        &self.player
    }

    pub fn window(&self) -> Option<&(AnyWindowHandle, WeakEntity<PlayerWindow>)> {
        self.window.as_ref()
    }

    pub fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        match choice {
            Choice::Toggle => self.player.update(cx, |player, cx| player.toggle(cx)),
            Choice::Next => self.player.update(cx, |player, cx| player.next(cx)),
            Choice::LoadAlbum => self.open(Page::Search, cx),
            Choice::Listen => self.open(Page::Listen, cx),
            Choice::Settings => self.open(Page::Settings, cx),
            Choice::About => self.open(Page::About, cx),
            Choice::Window if self.window.is_some() => self.close(cx),
            Choice::Window => self.open(Page::Player, cx),
            Choice::Quit => cx.quit(),
        }
    }

    /// Shows a page, in the window that is open or in a new one.
    fn open(&mut self, page: Page, cx: &mut Context<Self>) {
        if let Some((window, view)) = self.window.clone() {
            let shown = window.update(cx, |_, window, cx| {
                window.activate_window();
                view.update(cx, |view, cx| view.go(page, window, cx))
            });
            if shown.is_ok() {
                cx.activate(true);
                return;
            }
        }
        if self.tray.is_some() {
            // Not off the display, where it would change what the tests see.
            cx.set_reduce_motion(wants_less_motion());
        }
        let (player, options) = (self.player.clone(), options(self.bounds, cx));
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| PlayerWindow::new(player, page, window, cx))
        });
        self.opening = Some(cx.spawn(async move |shell, cx| match opened.await {
            Ok((window, view)) => {
                let _ = shell.update(cx, |shell, cx| {
                    // However it is closed, the record plays on.
                    cx.observe_release(&view, |shell, _, cx| {
                        shell.window = None;
                        shell.show_status(cx);
                    })
                    .detach();
                    shell.window = Some((window, view.downgrade()));
                    shell.show_status(cx);
                    cx.activate(true);
                });
            }
            Err(error) => tracing::error!("the window could not be opened: {error:#}"),
        }));
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some((window, _)) = self.window.take() {
            let bounds = window.update(cx, |_, window, _| {
                let bounds = window.window_bounds().get_bounds();
                window.remove_window();
                bounds
            });
            self.bounds = bounds.ok();
        }
        self.show_status(cx);
    }

    fn show_status(&mut self, cx: &mut Context<Self>) {
        let Some(tray) = &mut self.tray else { return };
        let deck = self.player.read(cx).deck();
        tray.show(Status {
            track: deck
                .track()
                .map(|track| format!("{} — {}", track.title, track.artist)),
            playing: deck.is_playing(),
            has_next: deck.has_next(),
            window_open: self.window.is_some(),
        });
    }
}
