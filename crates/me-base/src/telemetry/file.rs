use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LINE: usize = 32 * 1024;
const BACKUPS: usize = 3;

fn log_dir() -> Option<PathBuf> {
    let absolute = |key: &str| env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    if let Some(dir) = absolute("MENGINE_LOG_DIR") { return Some(dir); }
    let base = if cfg!(windows) { absolute("LOCALAPPDATA") }
        else if cfg!(target_os = "macos") { absolute("HOME").map(|p| p.join("Library/Logs")) }
        else { absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|p| p.join(".local/state"))) };
    base.map(|dir| dir.join("MEngine/Logs"))
}

pub fn player_log_path() -> Option<PathBuf> { Some(log_dir()?.join("Player.log")) }
pub fn editor_log_path() -> Option<PathBuf> { Some(log_dir()?.join("Editor.log")) }

fn generation(path: &Path, index: usize) -> PathBuf {
    if index == 0 { path.to_owned() } else { path.with_extension(format!("log.{index}")) }
}

fn log_size(path: &Path) -> io::Result<Option<u64>> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(Some(meta.len())),
        Ok(_) => Err(io::Error::other("expected regular log file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn lock(path: &Path) -> io::Result<fs::File> {
    let lock = path.with_extension("log.lock");
    log_size(&lock)?;
    let file = fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(lock)?;
    file.try_lock().map_err(io::Error::other)?;
    Ok(file)
}

fn append(path: &Path, record: &[u8], limit: u64) -> io::Result<()> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let _guard = lock(path)?;
    if log_size(path)?.is_some_and(|size| size.saturating_add(record.len() as u64) > limit) {
        for index in (0..BACKUPS).rev() {
            let src = generation(path, index);
            let dest = generation(path, index + 1);
            if log_size(&src)?.is_some() {
                log_size(&dest)?;
                fs::rename(src, dest)?;
            }
        }
    }
    fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(record)
}

/// Export oldest to newest. Never overwrite an existing destination.
pub fn export_log(path: &Path, destination: &Path) -> io::Result<u64> {
    let _guard = lock(path)?;
    if log_size(path)?.is_none() { return Err(io::ErrorKind::NotFound.into()); }
    let parent = |p: &Path| p.parent().filter(|v| !v.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize();
    let local = parent(path)? == parent(destination)?;
    let mut readers = Vec::new();
    for index in (0..=BACKUPS).rev() {
        let src = generation(path, index);
        if local && src.file_name().unwrap_or_default().eq_ignore_ascii_case(destination.file_name().unwrap_or_default()) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "reserved log path"));
        }
        if log_size(&src)?.is_some() { readers.push(fs::File::open(src)?.take(MAX_BYTES)); }
    }
    let mut out = fs::File::create_new(destination)?;
    let result = readers.iter_mut().try_fold(0, |n, reader| io::copy(reader, &mut out).map(|size| n + size));
    if result.is_err() { drop(out); let _ = fs::remove_file(destination); }
    result
}

pub(super) struct Log(pub(super) PathBuf);
pub(super) struct Line<'a> { path: &'a Path, level: Level, bytes: Vec<u8> }

impl<'a> MakeWriter<'a> for Log {
    type Writer = Line<'a>;
    fn make_writer(&'a self) -> Line<'a> { Line { path: &self.0, level: Level::INFO, bytes: Vec::new() } }
    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Line<'a> { Line { path: &self.0, level: *meta.level(), bytes: Vec::new() } }
}

impl Write for Line<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(&bytes[..bytes.len().min(MAX_LINE - self.bytes.len())]);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let message = String::from_utf8_lossy(&self.bytes);
        let message = message.trim_end().replace(['\r', '\n', '\0'], " ");
        let record = format!("[{time}] {} {message}\n", self.level);
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = WRITER.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(error) = append(self.path, record.as_bytes(), MAX_BYTES) {
            static WARNING: std::sync::Once = std::sync::Once::new();
            WARNING.call_once(|| eprintln!("MEngine file log unavailable: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, test: impl FnOnce(&Path)) {
        let root = env::temp_dir().join(format!("me-log-{name}-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        test(&root.join("Player.log"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rotates_and_exports_in_time_order_without_replacing_user_files() {
        fixture("rotate", |path| {
            append(path, b"0\n", 2).unwrap();
            assert_eq!(export_log(path, &generation(path, 1)).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
            for i in 1..6 { append(path, format!("{i}\n").as_bytes(), 2).unwrap(); }
            let dest = path.with_extension("txt");
            assert_eq!(export_log(path, &dest).unwrap(), 8);
            assert_eq!(fs::read_to_string(&dest).unwrap(), "2\n3\n4\n5\n");
            assert_eq!(export_log(path, &dest).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
            assert!(!generation(path, 4).exists());
        });
    }

    #[test]
    fn file_subscriber_emits_one_utf8_line_per_event() {
        fixture("events", |path| {
            let subscriber = tracing_subscriber::fmt().with_ansi(false).without_time().with_level(false).with_writer(Log(path.to_owned())).finish();
            tracing::subscriber::with_default(subscriber, || {
                tracing::warn!(target: "player", "玩家\n进入");
                tracing::error!(target: "script", "{}", "测".repeat(MAX_LINE));
            });
            let text = fs::read_to_string(path).unwrap();
            let mut lines = text.lines();
            assert!(lines.next().unwrap().ends_with("] WARN player: 玩家 进入"), "{:?}", &text[..text.floor_char_boundary(90)]);
            let second = lines.next().unwrap();
            assert!(second.contains("] ERROR script: ") && second.len() < MAX_LINE + 100);
            assert!(lines.next().is_none());
        });
    }
}
