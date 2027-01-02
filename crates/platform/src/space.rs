//! Walks a folder once on a worker, keeping only the largest entries of each level. Links, junctions and files that are
//! only in the cloud are not followed or counted.
pub use ardor_core::space::Summary;
use ardor_core::space::{Entry, Top, MIN_ENTRY, TOP};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_DEPTH: usize = 48;
const REPARSE: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x40000;
const RECALL_ON_DATA_ACCESS: u32 = 0x400000;

fn skipped(attrs: u32) -> bool {
    attrs & REPARSE != 0 || attrs & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

fn walk(dir: &Path, depth: usize, cancel: &AtomicBool, scanned: &mut u64, progress: &mut dyn FnMut(u64), last: &mut Instant) -> (u64, Top) {
    use std::os::windows::fs::MetadataExt;
    let mut top = Top::new(TOP);
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, top) };
    for ent in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return (total, top);
        }
        let path = ent.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if skipped(meta.file_attributes()) {
            continue;
        }
        let name = ent.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if depth >= MAX_DEPTH {
                continue;
            }
            let (size, _children) = walk(&path, depth + 1, cancel, scanned, progress, last);
            if cancel.load(Ordering::Relaxed) {
                return (total, top);
            }
            total = total.saturating_add(size);
            if size >= MIN_ENTRY {
                top.add(Entry { name, path: path.to_string_lossy().into_owned(), size, dir: true });
            }
        } else if meta.is_file() {
            let size = meta.len();
            total = total.saturating_add(size);
            *scanned = scanned.saturating_add(size);
            if last.elapsed() >= Duration::from_millis(100) {
                *last = Instant::now();
                progress(*scanned);
            }
            if size >= MIN_ENTRY {
                top.add(Entry { name, path: path.to_string_lossy().into_owned(), size, dir: false });
            }
        }
    }
    (total, top)
}

/// Walk `root` once. `None` when it was cancelled. `progress` hears how many bytes were looked at, at most ten times a
/// second. Only the largest entries of each folder are kept, so memory stays bounded.
pub fn scan(root: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Option<Summary> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut scanned = 0u64;
    let mut last = Instant::now();
    let (total, top) = walk(root, 0, cancel, &mut scanned, progress, &mut last);
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    progress(scanned);
    Some(Summary { total, entries: top.into_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_folder_is_empty_and_cancelled_scan_stops() {
        let cancel = AtomicBool::new(false);
        let s = scan(Path::new(r"Z:/no/such/folder/anywhere"), &cancel, &mut |_| {}).unwrap();
        assert_eq!((s.total, s.entries.len()), (0, 0));
        let cancel = AtomicBool::new(true);
        assert!(scan(Path::new("."), &cancel, &mut |_| {}).is_none());
    }
}
