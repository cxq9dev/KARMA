#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use karma_launcher::app::KARMALauncherApp;

fn parse_capture_demo_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--capture-demo" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

fn main() -> eframe::Result<()> {
    let capture_demo = parse_capture_demo_arg();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("KARMA Online")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "KARMA Online",
        options,
        Box::new(move |cc| Ok(Box::new(KARMALauncherApp::new(cc, capture_demo)))),
    )
}
