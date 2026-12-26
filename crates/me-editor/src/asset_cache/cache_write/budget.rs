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
const RETRY_INTERVAL: Duration = Duration::from_secs(1);

type RootUsage = Arc<Mutex<RootState>>;

#[derive(Default)]
struct RootState {
    usage: Option<Usage>,
    retry_after: Option<Instant>,
}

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
    pub(super) retained_temporary: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let Ok(mut root) = self.root.lock() else { return; };
        let Some(usage) = root.usage.as_mut() else { return; };
        usage.pending.remove(self.name);
        usage.reserved -= self.bytes;
        if self.published {
            let previous = usage.entries.insert(self.name.to_owned(), self.bytes).unwrap_or(0);
            usage.used = usage.used - previous + self.bytes;
        } else if self.retained_temporary {
            // The reservation bounds the retained bytes. A rescan can recover unused space.
            usage.used += self.bytes;
        }
    }
}

pub(super) fn reserve<'a>(directory: &Path, name: &'a OsStr, bytes: u64, limit: u64) -> Option<Reservation<'a>> {
    if limit == 0 { return None; }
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
    if state.retry_after.is_some_and(|retry| Instant::now() < retry) { return None; }
    if state.usage.as_ref().is_none_or(|usage| usage.pending.is_empty() && usage.measured.elapsed() >= RECHECK_INTERVAL) {
        // Release the old claim before reopening a directory that could have been replaced.
        state.usage = None;
        state.usage = claim_writer(directory).and_then(|writer| Usage::read(directory, writer));
        state.retry_after = state.usage.is_none().then(|| Instant::now() + RETRY_INTERVAL);
    }
    let usage = state.usage.as_mut()?;
    if usage.pending.contains(name) { return None; }
    if !usage.fits(bytes, limit) {
        if !usage.warned_full {
            usage.warned_full = true;
            let (used_bytes, reserved_bytes) = (usage.used, usage.reserved);
            drop(state);
            tracing::warn!(directory = %directory.display(), used_bytes, reserved_bytes, write_bytes = bytes, limit_bytes = limit,
                "Editor fast cache write would exceed the directory budget. Existing entries remain readable. Configure the limit with MENGINE_EDITOR_FAST_CACHE_MAX_MIB.");
        }
        return None;
    }
    usage.reserved += bytes;
    usage.pending.insert(name.to_owned());
    drop(state);
    Some(Reservation { root, name, bytes, published: false, retained_temporary: false })
}

struct Usage {
    _writer: Writer,
    entries: HashMap<OsString, u64>,
    pending: HashSet<OsString>,
    used: u64,
    reserved: u64,
    measured: Instant,
    warned_full: bool,
}

impl Usage {
    fn read(directory: &Path, writer: Writer) -> Option<Self> {
        let mut entries = HashMap::new();
        let mut used = 0u64;
        for entry in fs::read_dir(directory).ok()? {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || me_project::cache_paths::is_reparse_or_symlink(&meta) { continue; }
            used = used.checked_add(meta.len())?;
            entries.insert(entry.file_name(), meta.len());
        }
        Some(Self { _writer: writer, entries, pending: HashSet::new(), used, reserved: 0, measured: Instant::now(), warned_full: false })
    }

    fn fits(&self, bytes: u64, limit: u64) -> bool {
        self.used.checked_add(self.reserved).and_then(|used| used.checked_add(bytes)).is_some_and(|used| used <= limit)
    }
}

#[cfg(windows)]
type Writer = std::os::windows::io::OwnedHandle;

#[cfg(windows)]
fn claim_writer(directory: &Path) -> Option<Writer> {
    use std::os::windows::{ffi::OsStrExt, io::FromRawHandle};
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, SetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    // Use a stable path encoding across Rust toolchains.
    let key: Vec<u8> = directory.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
    let name: Vec<u16> = format!("Global\\MEgine.Editor.FastCache.{}", blake3::hash(&key).to_hex()).encode_utf16().chain([0]).collect();

    // SAFETY: name is NUL-terminated and null security attributes keep the handle non-inheritable.
    let (handle, exists) = unsafe {
        SetLastError(0);
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        (handle, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    if handle.is_null() { return None; }
    // SAFETY: CreateMutexW returned an owned handle. Its lifetime claims the name without taking the mutex.
    let handle = unsafe { Writer::from_raw_handle(handle) };
    (!exists).then_some(handle)
}

#[cfg(unix)]
type Writer = fs::File;

#[cfg(unix)]
fn claim_writer(directory: &Path) -> Option<Writer> {
    let writer = fs::File::open(directory).ok()?;
    writer.try_lock().ok()?;
    Some(writer)
}

#[cfg(not(any(windows, unix)))]
type Writer = ();

#[cfg(not(any(windows, unix)))]
fn claim_writer(_: &Path) -> Option<Writer> { Some(()) }

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> me_project::StagingDir {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        me_project::StagingDir::new(&artifacts).unwrap()
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn writer_claim_is_independent_per_directory_and_releases_on_drop() {
        let stage = stage();
        let base = stage.path().canonicalize().unwrap();
        let directory = base.join("cache");
        let other = base.join("other-cache");
        let moved = base.join("moved-cache");
        fs::create_dir(&directory).unwrap();
        fs::create_dir(&other).unwrap();

        let writer = claim_writer(&directory).unwrap();
        assert!(claim_writer(&directory).is_none());
        assert!(claim_writer(&other).is_some());
        fs::rename(&directory, &moved).unwrap();
        fs::rename(&moved, &directory).unwrap();
        assert!(claim_writer(&directory).is_none());
        drop(writer);
        assert!(claim_writer(&directory).is_some());
        assert_eq!(fs::read_dir(directory).unwrap().count(), 0);
    }

    #[test]
    fn rechecks_external_writes_and_cleanup_without_reusing_failed_measurements() {
        let stage = stage();
        let directory = stage.path().canonicalize().unwrap().join("cache");
        fs::create_dir(&directory).unwrap();
        let name = OsStr::new("new.bin");
        let pending = reserve(&directory, name, 1, 4).unwrap();
        let root = Arc::clone(&pending.root);
        let expire = || root.lock().unwrap().usage.as_mut().unwrap().measured -= RECHECK_INTERVAL;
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
        {
            let state = root.lock().unwrap();
            assert!(state.usage.is_none());
            assert!(state.retry_after.is_some());
        }
        fs::create_dir(&directory).unwrap();
        #[cfg(any(windows, unix))]
        {
            let _writer = claim_writer(&directory).unwrap();
            root.lock().unwrap().retry_after = None;
            assert!(reserve(&directory, name, 1, 4).is_none());
            assert!(root.lock().unwrap().retry_after.is_some());
        }

        // Exercise the waiting and retry paths without waiting for the real clock.
        root.lock().unwrap().retry_after = Some(Instant::now() + RECHECK_INTERVAL);
        assert!(reserve(&directory, name, 1, 4).is_none());
        root.lock().unwrap().retry_after = None;
        assert!(reserve(&directory, name, 1, 4).is_some());
    }

    #[test]
    fn budget_warning_resets_after_a_successful_rescan() {
        let stage = stage();
        let directory = stage.path().canonicalize().unwrap();
        fs::write(directory.join("cached.bin"), b"12").unwrap();
        let first = OsStr::new("first.bin");
        let second = OsStr::new("second.bin");
        assert!(reserve(&directory, first, 1, 0).is_none());

        let pending = reserve(&directory, first, 2, 4).unwrap();
        let root = Arc::clone(&pending.root);
        let warned = || root.lock().unwrap().usage.as_ref().unwrap().warned_full;
        assert!(!warned());
        assert!(reserve(&directory, first, 2, 4).is_none());
        assert!(!warned());
        assert!(reserve(&directory, second, 1, 4).is_none());
        assert!(warned());
        assert!(reserve(&directory, second, 1, 4).is_none());
        drop(pending);

        assert!(reserve(&directory, second, 1, 4).is_some());
        assert!(warned());
        root.lock().unwrap().usage.as_mut().unwrap().measured -= RECHECK_INTERVAL;
        assert!(reserve(&directory, second, 1, 4).is_some());
        assert!(!warned());
        assert!(reserve(&directory, second, 3, 4).is_none());
        assert!(warned());
    }

    #[test]
    fn retained_temporary_remains_charged_until_rescan() {
        let stage = stage();
        let directory = stage.path().canonicalize().unwrap();
        let first = OsStr::new("first.bin");
        let second = OsStr::new("second.bin");
        let third = OsStr::new("third.bin");
        fs::write(directory.join(first), b"x").unwrap();

        let mut stranded = reserve(&directory, first, 4, 8).unwrap();
        let pending = reserve(&directory, second, 3, 8).unwrap();
        let root = Arc::clone(&stranded.root);
        fs::write(directory.join(".cache-failed.tmp"), b"xx").unwrap();
        stranded.retained_temporary = true;
        drop(stranded);
        assert!(reserve(&directory, third, 1, 8).is_none());
        drop(pending);

        assert!(reserve(&directory, first, 3, 8).is_some());
        assert!(reserve(&directory, first, 4, 8).is_none());
        root.lock().unwrap().usage.as_mut().unwrap().measured -= RECHECK_INTERVAL;
        assert!(reserve(&directory, first, 5, 8).is_some());
        assert_eq!(fs::read(directory.join(first)).unwrap(), b"x");
    }

    #[test]
    fn simultaneous_reservations_are_counted_and_released() {
        let stage = stage();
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
