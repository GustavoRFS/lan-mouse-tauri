pub mod clipboard;
mod file_offer;
mod lazy_files;
pub(crate) mod notify;
pub mod tray;

#[cfg(windows)]
pub(crate) mod windows_file_offer;

#[cfg(target_os = "linux")]
pub(crate) mod linux_lazy_clipboard;

#[cfg(target_os = "macos")]
pub mod macos_privacy;

pub use notify::{transfer_failed, transfer_started};
