//! Identifies the version of a file the user looked at.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Size and modification time of a file, to notice later changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// Size in bytes.
    pub size: u64,
    /// Nanoseconds since 1970, negative before.
    pub modified: i128,
}

impl Stamp {
    /// Reads the stamp of a file, or `None` if the system does not provide it.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        let modified = match metadata.modified().ok()?.duration_since(UNIX_EPOCH) {
            Ok(after) => i128::try_from(after.as_nanos()).ok()?,
            Err(before) => -i128::try_from(before.duration().as_nanos()).ok()?,
        };
        Some(Self {
            size: metadata.len(),
            modified,
        })
    }
}
