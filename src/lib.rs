#![cfg(windows)]

/// Where updates come from. `build.ps1` marks the official builds.
pub const PROGRAM: barkit::update::Program = barkit::update::Program {
    repository: "megatocha/QuickBar",
    file: "QuickBar.exe",
    version: env!("CARGO_PKG_VERSION"),
    official: option_env!("QUICKBAR_OFFICIAL").is_some(),
};

pub mod app;
pub mod audio;
pub mod battery;
pub mod bluetooth;
pub mod ddc;
pub mod exe;
pub mod hand;
pub mod icons;
pub mod keys;
pub mod lang;
pub mod layouts;
pub mod media;
pub mod monitors;
pub mod network;
pub mod panel;
pub mod schedule;
pub mod screens;
pub mod settings;
pub mod switches;
pub mod tray;
pub mod ui;
