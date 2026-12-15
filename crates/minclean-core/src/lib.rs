pub mod audit;
pub mod cleaner;
pub mod dedup;
pub mod platform;
pub mod scanner;
pub mod settings;
pub mod uninstaller;
pub mod updater;

pub use platform::{DriveInfo, ElevationStatus, MediaType};
pub use scanner::arena::{FileArena, ScanMode, ScanSummary};
pub use settings::AppSettings;
