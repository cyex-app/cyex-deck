//! Settings storage (2.8, 2.9, X6).
//!
//! One JSON file per [`Partition`] in the settings folder. The first save of each day
//! snapshots the files to `backups/yyyy-mm-dd/`; the newest [`BACKUP_DAYS`] snapshots
//! are kept. Partitions export to a file or a share code and import back after
//! validation against their schema.

// V117-02 `println!` and `eprintln!` that never panic when the stream is closed (a launcher
// that went away): they shadow std's for the whole crate. See `cyex_core::stdio`.
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { ::cyex_core::stdio::err_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::err_line(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { ::cyex_core::stdio::out_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::out_line(format_args!($($t)*)) };
}

mod backup;
mod broken;
pub mod chatterino;
mod clock;
mod cuts;
mod error;
mod fsutil;
mod legacy;
mod merge;
pub mod migrate;
mod partition;
mod paths;
mod rescue;
pub mod schema;
/// V116-24
pub mod services;
mod store;
pub mod theme_code;
mod transfer;

#[cfg(test)]
mod docs;
#[cfg(test)]
mod testutil;
#[cfg(test)]
#[path = "../../chat/src/fuzz.rs"]
mod fuzz;
#[cfg(test)]
mod fuzz_tests;

pub use backup::{BACKUP_DAYS, BackupStatus};
pub use broken::BrokenFile;
pub use clock::{Clock, SystemClock};
pub use error::{Error, Result};
/// V110-F82 Temp file and rename, for stores outside this crate.
pub use fsutil::{write_atomic, write_atomic_via};
pub use legacy::MergeReport;
pub use partition::Partition;
pub use schema::Schema;
pub use store::{FlushDone, FlushJob, LoadReport, Store, flag_var};
pub use transfer::{Bundle, MAX_IMPORT_BYTES, Review, suggested_file_name};
