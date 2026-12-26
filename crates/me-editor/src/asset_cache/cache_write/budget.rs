use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_LIMIT_MIB: u64 = 16 * 1024;
const MIB: u64 = 1024 * 1024;
const RECHECK_INTERVAL: Duration = Duration::from_secs(30);
const MAX_IDLE_ROOTS: usize = 8;

type RootUsage = Arc<Mutex<Option<Usage>>>;

pub(super) fn limit() -> u64 {
    static LIMIT: OnceLock<u64> = OnceLock::new();
    *LIMIT.get_or_init(|| std::env::var("MENGINE_EDITOR_FAST_CACHE_MAX_MIB").ok()
        .and_then(|value| value.parse::<u64>().ok()).and_then(|mib| mib.checked_mul(MIB))
        .unwrap_or(DEFAULT_LIMIT_MIB * MIB))
}

pub(super) struct Reservation<'a> {
    root: RootUsage,
    name: &'a OsStr,
    bytes: u64,
    pub(super) published: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let Ok(mut root) = self.root.lock() else { return; };
        let Some(usage) = root.as_mut() else { return; };
        usage.pending.remove(self.name);
        usage.reserved -= self.bytes;
        if self.published {
            let previous = usage.entries.insert(self.name.to_owned(), self.bytes).unwrap_or(0);
            usage.used = usage.used - previous + self.bytes;
        }
    }
}

pub(super) fn reserve<'a>(directory: &Path, name: &'a OsStr, bytes: u64, limit: u64) -> Option<Reservation<'a>> {
    static ROOTS: OnceLock<Mutex<HashMap<PathBuf, RootUsage>>> = OnceLock::new();
    let roots = ROOTS.get_or_init(|| Mutex::new(HashMap::new()));
    let root = {
        let mut roots = roots.lock().ok()?;
        match roots.get(directory) {
            Some(root) => Arc::clone(root),
            None => {
                // Project switches must not retain inventories for every project opened in a session.
                if roots.len() >= MAX_IDLE_ROOTS { roots.retain(|_, root| Arc::strong_count(root) > 1); }
                Arc::clone(roots.entry(directory.to_owned()).or_default())
            }
        }
    };
    let mut state = root.lock().ok()?;
    // Other editors can share this project. Reconcile their writes or an external cleanup without scanning on hits.
    if state.as_ref().is_none_or(|usage| usage.pending.is_empty() && usage.measured.elapsed() >= RECHECK_INTERVAL) {
        *state = Usage::read(directory);
    }
    let usage = state.as_mut()?;
    if usage.pending.contains(name) || !usage.fits(bytes, limit) { return None; }
    usage.reserved += bytes;
    usage.pending.insert(name.to_owned());
    drop(state);
    Some(Reservation { root, name, bytes, published: false })
}

struct Usage {
    entries: HashMap<OsString, u64>,
    pending: HashSet<OsString>,
    used: u64,
    reserved: u64,
    measured: Instant,
}

impl Usage {
    fn read(directory: &Path) -> Option<Self> {
        let mut entries = HashMap::new();
        let mut used = 0u64;
        for entry in fs::read_dir(directory).ok()? {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || me_project::cache_paths::is_reparse_or_symlink(&meta) { continue; }
            used = used.checked_add(meta.len())?;
            entries.insert(entry.file_name(), meta.len());
        }
        Some(Self { entries, pending: HashSet::new(), used, reserved: 0, measured: Instant::now() })
    }

    fn fits(&self, bytes: u64, limit: u64) -> bool {
        self.used.checked_add(self.reserved).and_then(|used| used.checked_add(bytes)).is_some_and(|used| used <= limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechecks_external_writes_and_cleanup_without_reusing_failed_measurements() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let directory = stage.path().canonicalize().unwrap().join("cache");
        fs::create_dir(&directory).unwrap();
        let name = OsStr::new("new.bin");
        let pending = reserve(&directory, name, 1, 4).unwrap();
        let root = Arc::clone(&pending.root);
        let expire = || root.lock().unwrap().as_mut().unwrap().measured -= RECHECK_INTERVAL;
        drop(pending);
        fs::write(directory.join("external.bin"), b"full").unwrap();
        expire();
        assert!(reserve(&directory, name, 1, 4).is_none());
        fs::remove_file(directory.join("external.bin")).unwrap();
        expire();
        assert!(reserve(&directory, name, 4, 4).is_some());
        fs::remove_dir(&directory).unwrap();
        expire();
        assert!(reserve(&directory, name, 1, 4).is_none());
        assert!(root.lock().unwrap().is_none());
    }

    #[test]
    fn simultaneous_reservations_are_counted_and_released() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let directory = stage.path().canonicalize().unwrap();
        let first = OsStr::new("first.bin");
        let second = OsStr::new("second.bin");
        let pending = reserve(&directory, first, 4, 7).unwrap();
        std::thread::scope(|scope| scope.spawn(|| {
            assert!(reserve(&directory, first, 1, 7).is_none());
            assert!(reserve(&directory, second, 4, 7).is_none());
            assert!(reserve(&directory, second, 3, 7).is_some());
        }).join().unwrap());
        drop(pending);
        assert!(reserve(&directory, second, 7, 7).is_some());
        assert_eq!(fs::read_dir(directory).unwrap().count(), 0);
    }
}
