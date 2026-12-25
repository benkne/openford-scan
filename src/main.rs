#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::collapsible_match, clippy::too_many_arguments)]

mod app;
mod elm;
mod obd;
mod sim;
mod widgets;
mod worker;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default().with_title("OpenFord Scan").with_inner_size([1280.0, 800.0]).with_min_inner_size([980.0, 640.0]);
    match eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-small.png")) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => eprintln!("could not load the window icon: {e}"),
    }
    if shot.is_some() {
        // Screenshot mode renders in the background without stealing focus.
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    let demo = args.iter().position(|a| a == "--demo").and_then(|i| args.get(i + 1)).cloned();
    let theme = args.iter().position(|a| a == "--theme").and_then(|i| args.get(i + 1)).cloned();
    eframe::run_native("OpenFord Scan", options, Box::new(move |cc| Box::new(app::App::new(cc, shot, demo, theme))))
}
