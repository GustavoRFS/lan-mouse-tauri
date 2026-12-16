mod audio;
mod capture;
pub mod capture_test;
pub mod client;
mod clipboard;
pub mod config;
mod connect;
mod crypto;
#[cfg(feature = "tauri")]
pub mod desktop;
mod dns;
pub mod embedded_service;
mod emulation;
pub mod emulation_test;
mod file_transfer;
mod hotkey;
mod keyboard_layout;
mod listen;
pub mod monitor_grid;
pub mod service;
#[cfg(feature = "tauri")]
pub mod tauri_app;
