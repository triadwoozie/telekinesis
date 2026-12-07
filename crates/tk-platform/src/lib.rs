pub mod defender;
pub mod deps;
pub mod error;
pub mod launch;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod prefix;
pub mod registry;
pub mod runners;
pub mod snapshots;
pub mod telemetry;
#[cfg(target_os = "windows")]
pub mod windows;

pub use error::PlatformError;
