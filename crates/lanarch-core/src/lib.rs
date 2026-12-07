//! Shared core utilities for the Lanarch operating system userland.

pub mod exec;
pub mod info;
pub mod ui;

/// Distribution display name.
pub const OS_NAME: &str = "Lanarch Linux";

/// Distribution short identifier matching `/etc/os-release`.
pub const OS_ID: &str = "lanarch";

/// Short tagline shown in banners and metadata.
pub const OS_TAGLINE: &str = "Arch Linux foundation, Rust-powered userland";
