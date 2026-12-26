use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

mod budget;

pub(super) fn write(path: &Path, chunks: &[&[u8]]) -> Option<()> {
    write_with_limit(path, chunks, budget::limit())
}

fn write_with_limit(path: &Path, chunks: &[&[u8]], limit: u64) -> Option<()> {
    let size = chunks.iter().try_fold(0u64, |total, chunk| total.checked_add(chunk.len() as u64))?;
    if size == 0 || size > limit { return None; }
    let parent = path.parent()?;
    if !parent.ends_with("Library/Cache/fast_v4") { return None; }
    let cache = parent.parent()?;
    let library = cache.parent()?;
    let _directories = [pin_or_create(library)?, pin_or_create(cache)?, pin_or_create(parent)?];
    let parent = parent.canonicalize().ok()?;
    #[cfg(windows)]
    let _reservation = windows::reserve(&parent, size)?;
    let name = path.file_name()?;
    let mut reservation = budget::reserve(&parent, name, size, limit)?;
    let temporary = parent.join(format!(".cache-{}.tmp", me_project::unique_id().ok()?));
    write_then_publish(&temporary, &parent.join(name), |file| {
        for chunk in chunks { file.write_all(chunk)?; }
        Ok(())
    }, || reservation.retained_temporary = true).ok()?;
    reservation.published = true;
    Some(())
}

#[cfg(not(any(windows, unix)))]
fn pin_or_create(_: &Path) -> Option<File> { None }

#[cfg(any(windows, unix))]
fn pin_or_create(path: &Path) -> Option<File> {
    match me_project::pin_plain_directory(path) {
        Ok(directory) => Some(directory),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match fs::create_dir(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
            me_project::pin_plain_directory(path).ok()
        }
        Err(_) => None,
    }
}

fn write_then_publish(temporary: &Path, target: &Path, write: impl FnOnce(&mut File) -> io::Result<()>, on_retained: impl FnOnce()) -> io::Result<()> {
    let mut file = File::create_new(temporary)?;
    let written = write(&mut file);
    drop(file);
    let published = written.and_then(|()| fs::rename(temporary, target));
    if published.is_err() && fs::remove_file(temporary).is_err_and(|error| error.kind() != io::ErrorKind::NotFound) {
        on_retained();
    }
    published
}

#[cfg(all(test, windows))]
std::thread_local! {
    static TEST_AVAILABLE_BYTES: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(all(test, windows))]
pub(super) fn test_available_bytes(bytes: u64) -> impl Drop {
    struct Restore(Option<u64>);
    impl Drop for Restore {
        fn drop(&mut self) { TEST_AVAILABLE_BYTES.set(self.0); }
    }
    Restore(TEST_AVAILABLE_BYTES.replace(Some(bytes)))
}

#[cfg(windows)]
mod windows {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    const MIN_FREE_BYTES: u64 = 256 * 1024 * 1024;
    static RESERVED_BYTES: AtomicU64 = AtomicU64::new(0);

    pub(super) struct Reservation<'a> {
        reserved: &'a AtomicU64,
        size: u64,
    }

    impl Drop for Reservation<'_> {
        fn drop(&mut self) { self.reserved.fetch_sub(self.size, Ordering::Relaxed); }
    }

    pub(super) fn reserve(parent: &Path, size: u64) -> Option<Reservation<'static>> {
        reserve_bytes(&RESERVED_BYTES, size, || available_bytes(parent))
    }

    fn reserve_bytes(reserved: &AtomicU64, size: u64, available: impl FnOnce() -> Option<u64>) -> Option<Reservation<'_>> {
        // Count in-flight writes before checking free space. A process-wide counter also covers volume aliases.
        let previous = reserved.try_update(Ordering::Relaxed, Ordering::Relaxed, |total| total.checked_add(size)).ok()?;
        let reservation = Reservation { reserved, size };
        let required = MIN_FREE_BYTES.checked_add(previous)?.checked_add(size)?;
        if available()? < required { return None; }
        Some(reservation)
    }

    fn available_bytes(parent: &Path) -> Option<u64> {
        #[cfg(test)]
        if let Some(bytes) = super::TEST_AVAILABLE_BYTES.get() { return Some(bytes); }
        let mut wide: Vec<u16> = parent.as_os_str().encode_wide().collect();
        if wide.last() != Some(&(b'\\' as u16)) { wide.push(b'\\' as u16); }
        wide.push(0);
        let mut available = 0;
        // SAFETY: wide is NUL-terminated and available is valid for the API's u64 output.
        let result = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, null_mut(), null_mut()) };
        (result != 0).then_some(available)
    }

    #[cfg(test)]
    #[test]
    fn reservation_rejects_low_space_and_accounts_for_in_flight_writes() {
        let reserved = AtomicU64::new(0);
        let enough = MIN_FREE_BYTES + 128;
        assert!(reserve_bytes(&reserved, 128, || Some(enough - 1)).is_none());
        assert!(reserve_bytes(&reserved, 128, || None).is_none());
        assert!(reserve_bytes(&reserved, u64::MAX, || unreachable!()).is_none());
        let first = reserve_bytes(&reserved, 128, || Some(enough)).unwrap();
        assert!(reserve_bytes(&reserved, u64::MAX, || unreachable!()).is_none());
        std::thread::scope(|scope| {
            let second = scope.spawn(|| {
                assert!(reserve_bytes(&reserved, 1, || Some(enough)).is_none());
                reserve_bytes(&reserved, 1, || Some(enough + 1)).unwrap()
            }).join().unwrap();
            drop(first);
            assert!(reserve_bytes(&reserved, 128, || Some(enough)).is_none());
            drop(second);
        });
        assert!(reserve_bytes(&reserved, 128, || Some(enough)).is_some());
        assert_eq!(reserved.load(Ordering::Relaxed), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_preserves_entries_and_counts_successful_replacements() {
        #[cfg(windows)]
        let _space = test_available_bytes(u64::MAX);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let cache = stage.path().join("Library/Cache/fast_v4");
        fs::create_dir_all(&cache).unwrap();
        let target = cache.join("entry.bin");
        let second = cache.join("second.bin");
        fs::write(&target, b"old").unwrap();
        assert!(write_with_limit(&second, &[b"12345"], 7).is_none());
        assert!(!second.exists());
        assert_eq!(write_with_limit(&target, &[b"data"], 7), Some(()));
        assert_eq!(write_with_limit(&second, &[b"new"], 7), Some(()));
        assert!(write_with_limit(&second, &[b"x"], 7).is_none());
        assert_eq!(fs::read(target).unwrap(), b"data");
        assert_eq!(fs::read(second).unwrap(), b"new");
        assert_eq!(fs::read_dir(cache).unwrap().count(), 2);
    }

    #[test]
    fn cache_write_creates_missing_directories_in_order() {
        #[cfg(windows)]
        let _space = test_available_bytes(u64::MAX);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        for prefix in ["", "Library", "Library/Cache"] {
            let root = stage.path().join(format!("project-{}", prefix.len()));
            fs::create_dir_all(root.join(prefix)).unwrap();
            let target = root.join("Library/Cache/fast_v4/test.bin");
            assert_eq!(write_with_limit(&target, &[b"new"], 16), Some(()));
            assert_eq!(fs::read(target).unwrap(), b"new");
        }
    }

    #[test]
    fn zero_budget_does_not_create_cache_directories() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let target = stage.path().join("Library/Cache/fast_v4/test.bin");
        assert!(write_with_limit(&target, &[b"new"], 0).is_none());
        assert!(!stage.path().join("Library").exists());
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn cache_write_rejects_links_at_each_cache_directory_level() {
        #[cfg(windows)]
        let _space = test_available_bytes(u64::MAX);
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let outside = stage.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let target = stage.path().join("Library/Cache/fast_v4/test.bin");
        for component in ["Library", "Library/Cache", "Library/Cache/fast_v4"] {
            let link = stage.path().join(component);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000).current_dir(stage.path())
                    .args(["/d", "/c", "mklink", "/J"]).arg(component.replace('/', "\\")).arg("outside").output().unwrap();
                assert!(output.status.success(), "{output:?}");
                assert_eq!(link.canonicalize().unwrap(), outside.canonicalize().unwrap());
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&outside, &link).unwrap();

            assert!(write_with_limit(&target, &[b"new"], 16).is_none(), "{component}");
            assert!(fs::read_dir(&outside).unwrap().next().is_none(), "{component}");
            #[cfg(windows)]
            fs::remove_dir(link).unwrap();
            #[cfg(unix)]
            fs::remove_file(link).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn blocked_temporary_cleanup_reports_retained_file_and_preserves_target() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let target = stage.path().join("entry.bin");
        let temporary = stage.path().join(".our.tmp");
        fs::write(&target, b"old").unwrap();
        let mut blocker = None;
        let mut retained = false;
        let result = write_then_publish(&temporary, &target, |file| {
            file.write_all(b"new")?;
            blocker = Some(fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&temporary)?);
            Ok(())
        }, || retained = true);

        assert!(result.is_err() && retained);
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&temporary).unwrap(), b"new");
        drop(blocker);
        fs::remove_file(temporary).unwrap();
    }

    #[test]
    fn partial_write_failure_preserves_the_target_and_removes_its_temp() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let target = stage.path().join("entry.bin");
        let temporary = stage.path().join(".our.tmp");
        let unrelated = stage.path().join(".other.tmp");
        fs::write(&target, b"existing cache").unwrap();
        fs::write(&unrelated, b"other writer").unwrap();

        let result = write_then_publish(&temporary, &target, |file| {
            file.write_all(b"incomplete")?;
            Err(io::Error::other("injected write failure"))
        }, || panic!("deleted temporary must release its reservation"));
        assert!(result.is_err());
        assert!(!temporary.exists());
        assert_eq!(fs::read(target).unwrap(), b"existing cache");
        assert_eq!(fs::read(unrelated).unwrap(), b"other writer");
    }
}
