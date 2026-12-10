pub mod log;

pub mod app;
pub mod browsers;
pub mod cloud;
pub mod config;
pub mod db;
pub mod emulators;
pub mod menu;
pub mod paths;
pub mod registry;
pub mod resolve;
pub mod scan;
pub mod souls;
pub mod update;
pub mod vault;
pub mod watch;
pub mod online;
pub mod helper;
pub mod i18n;

pub use app::*;

/// curl ships with Windows 10+ as curl.exe; elsewhere it is plain curl.
pub const CURL: &str = if cfg!(windows) { "curl.exe" } else { "curl" };
