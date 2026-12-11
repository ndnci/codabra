//! `codabra-desktop`: Codabra's desktop application. Create a project, see the whole
//! application on a canvas, edit its specification with live checking, and generate and run
//! its targets.
//!
//! Usage: `codabra-desktop [DIR]` opens the project in DIR, or the list of projects.

// A window application on Windows: no console opens with it.
#![cfg_attr(windows, windows_subsystem = "windows")]

/// A shortcut with the platform's primary modifier: Cmd on macOS, Ctrl elsewhere.
#[cfg(target_os = "macos")]
macro_rules! primary {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! primary {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

mod app;
mod assets;
mod editor;
mod graph;
mod home;
mod input;
mod overview;
mod project;
mod recent;
mod runner;
mod theme;
mod ui;
mod workspace;

use std::path::PathBuf;

use gpui::App;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("codabra-desktop {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "codabra-desktop {}\n\nUsage: codabra-desktop [DIR]\n\nOpens the Codabra project in DIR, or the list of projects.",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let open = args.iter().find(|a| !a.starts_with('-')).map(PathBuf::from);

    gpui_platform::application().with_assets(assets::Assets).run(move |cx: &mut App| {
        if let Err(error) = cx.text_system().add_fonts(assets::FONTS.iter().map(|font| std::borrow::Cow::Borrowed(*font)).collect()) {
            eprintln!("codabra-desktop: the interface font could not be loaded ({error}); using the system's");
        }
        cx.set_global(theme::Theme::for_appearance(cx.window_appearance()));
        input::bind_keys(cx);
        editor::bind_keys(cx);
        app::bind_keys(cx);
        app::open_window(open, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
}
