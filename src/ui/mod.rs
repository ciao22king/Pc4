//! UI Module — Pc4 PS4 Emulator
//!
//! Desktop interface built with eframe/egui in a restrained dark palette.

pub mod about;
pub mod app;
pub mod game_card;
pub mod game_library;
pub mod icons;
pub mod loading;
pub mod log_panel;
pub mod menu_bar;
pub mod properties;
pub mod settings;
pub mod status_bar;
pub mod theme;

pub use app::Pc4App;
