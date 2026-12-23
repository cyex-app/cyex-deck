//! Captions pass 7: how much room a drive has left for this user, before a big download.

#[cfg(not(windows))]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use linux as os;
#[cfg(windows)]
use windows as os;

use std::path::Path;

/// Free bytes on the drive that holds `path` (or, before it exists, its nearest folder that
/// does). `None`: the system doesn't say.
pub fn free(path: &Path) -> Option<u64> {
    path.ancestors().find(|p| p.is_dir()).and_then(os::free)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_that_does_not_exist_yet_counts_by_its_drive() {
        let there = std::env::temp_dir();
        let room = super::free(&there).expect("the temp folder has a drive");
        assert!(room > 0);
        assert!(super::free(&there.join("not/yet/there")).is_some());
    }
}
