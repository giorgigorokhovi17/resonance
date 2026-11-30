//! Online metadata and, in the GitHub build, optional music downloads.

#[cfg(not(feature = "microsoft-store"))]
pub mod commands;
#[cfg(not(feature = "microsoft-store"))]
pub mod links;
pub mod lyrics_search;
#[cfg(not(feature = "microsoft-store"))]
pub mod missing;
pub mod similar;
#[cfg(not(feature = "microsoft-store"))]
pub mod soulseek;
#[cfg(not(feature = "microsoft-store"))]
pub mod versions;
#[cfg(not(feature = "microsoft-store"))]
pub mod youtube;
