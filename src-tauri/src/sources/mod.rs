//! Getting music in from elsewhere: the sources live in the core; the app adds its Tauri
//! commands and where the Soulseek sign-in is kept.

pub use undertone_core::sources::*;

pub mod commands;
#[cfg_attr(target_os = "android", path = "../mobile/credentials.rs")]
#[cfg_attr(not(any(windows, target_os = "android")), path = "credentials_unavailable.rs")]
pub mod credentials;
