//! Starts QL Deck.

// Without a console window of its own on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

extern crate alloc;

use alloc::boxed::Box;
use alloc::sync::Arc;
use std::path::{Path, PathBuf};

use clap::Parser;
use eframe::egui;
use ql_deck::demos::LocalFolder;
use ql_deck::{App, Connections, FolderPicker, MapPlaces};

/// QL Deck: browses the recordings (`.dm_sqx`) of shinqlx and converts them to demos.
#[derive(Debug, Parser)]
#[command(name = "ql_deck", version, about)]
struct Args {
    /// The folder with recordings to show.
    folder: Option<PathBuf>,
}

/// The folder dialog of the operating system.
struct SystemDialog;

impl FolderPicker for SystemDialog {
    fn pick(&self, title: &str, start: Option<&Path>) -> Option<PathBuf> {
        let dialog = rfd::FileDialog::new().set_title(title);
        match start {
            Some(start) => dialog.set_directory(start),
            None => dialog,
        }
        .pick_folder()
    }

    fn pick_file(&self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).pick_file()
    }
}

fn main() -> eframe::Result {
    let arguments = Args::parse();
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("ql_deck")
        .with_inner_size([1000.0, 720.0]);
    if let Some(icon) = ql_deck::icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "ql_deck",
        options,
        Box::new(move |creation| {
            let mut app = App::new(Box::new(SystemDialog), Connections::of_user())
                .with_maps(MapPlaces::of_user())
                .with_sound();
            if let Some(graphics) = &creation.wgpu_render_state {
                app = app.with_graphics(graphics.clone());
            }
            if let Some(folder) = arguments.folder {
                app.open(Arc::new(LocalFolder::new(folder)), &creation.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}
