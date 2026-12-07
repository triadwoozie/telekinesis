pub mod classifier;
pub mod db;
pub mod detect;
pub mod error;
pub mod hash;
#[cfg(target_os = "linux")]
pub mod lutris;
pub mod models;
pub mod paths;
pub mod pe;
pub mod steam;

pub use db::Database;
pub use error::CoreError;
pub use models::*;
pub use paths::AppPaths;
