//! A bounded disk cache for native, non-sliced Project images. Every slot is optional.
use image::{ImageFormat, RgbaImage};
use me_project::{cache_paths::to_verbatim_fs_path, open_plain_file, pin_plain_directory};
use std::{
    fs::{self, File, Metadata},
    io::{Cursor, ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

const MAGIC: &[u8; 8] = b"METHUMBD";
// v2 filters RGBA8 previews by alpha coverage instead of averaging hidden RGB.
const VERSION: u32 = 2;
const HEADER: usize = 88;
const FOLDER: &str = "ProjectThumbnailCache";
const ENCODED_THRESHOLD: u64 = 64 * 1024;
const DECODED_EDGE: u32 = 512;
const MAX_SOURCE: u64 = 64 * 1024 * 1024 + 1024;
const MAX_EDGE: u32 = 160;

pub(super) fn eligible_size(bytes: u64) -> bool {
    (1..=MAX_SOURCE).contains(&bytes)
}

#[cfg(unix)]
pub(super) fn change_token(path: &Path, meta: &Metadata) -> Option<[u64; 3]> {
    use std::os::unix::fs::MetadataExt;
    let _ = path;
    Some([meta.ctime() as u64, meta.ctime_nsec() as u64, meta.ino()])
}

#[cfg(windows)]
pub(super) fn change_token(path: &Path, _: &Metadata) -> Option<[u64; 3]> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };
    let file = open_plain_file(path, false, false).ok()?;
    let handle = file.as_raw_handle();
    let mut times = FILE_BASIC_INFO::default();
    let mut identity = BY_HANDLE_FILE_INFORMATION::default();
    // The file stays open while the OS fills the correctly sized records.
    let success = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileBasicInfo,
            (&raw mut times).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        ) != 0
            && GetFileInformationByHandle(handle, &raw mut identity) != 0
    };
    success.then_some([
        times.ChangeTime as u64,
        (u64::from(identity.nFileIndexHigh) << 32) | u64::from(identity.nFileIndexLow),
        u64::from(identity.dwVolumeSerialNumber),
    ])
}

#[cfg(not(any(windows, unix)))]
pub(super) fn change_token(_: &Path, _: &Metadata) -> Option<[u64; 3]> {
    None
}

struct Slot {
    path: PathBuf,
    _pins: Vec<File>,
    entry: Option<(File, [u8; HEADER])>,
}

fn folder(project: &Path, create: bool) -> Option<(PathBuf, Vec<File>)> {
    let mut dir = project.to_owned();
    let mut pins = vec![pin_plain_directory(&dir).ok()?];
    for component in ["Library", FOLDER] {
        dir.push(component);
        if create {
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        pins.push(pin_plain_directory(&dir).ok()?);
    }
    Some((dir, pins))
}

struct Key {
    digest: blake3::Hash,
    edge: u32,
}

impl Key {
    fn new(encoded: &[u8], format: ImageFormat, edge: u32) -> Option<Self> {
        let codec = match format {
            ImageFormat::Png => b"png".as_slice(),
            ImageFormat::Jpeg => b"jpeg".as_slice(),
            ImageFormat::WebP => b"webp".as_slice(),
            ImageFormat::Tga => b"tga".as_slice(),
            _ => return None,
        };
        let mut hash = blake3::Hasher::new();
        hash.update(MAGIC);
        hash.update(&VERSION.to_le_bytes());
        hash.update(&edge.to_le_bytes());
        hash.update(codec);
        hash.update(&[0]);
        hash.update(encoded);
        Some(Self {
            digest: hash.finalize(),
            edge,
        })
    }

    fn slot(&self, project: &Path, create: bool) -> Option<Slot> {
        let (dir, pins) = folder(project, create)?;
        // At most 256 × (160×160 RGBA + header). An odd stride visits distinct
        // slots. Stop at an empty slot, and cap disk work even in a full cache.
        let digest = self.digest.as_bytes();
        let step = digest[1] | 1;
        let mut index = digest[0];
        let mut victim = None;
        for _ in 0..12 {
            let path = dir.join(format!("{index:02x}.bin"));
            let mut file = match open_plain_file(&path, false, false) {
                Ok(file) => file,
                Err(error) if create && error.kind() == ErrorKind::NotFound => {
                    return Some(Slot {
                        path,
                        _pins: pins,
                        entry: None,
                    });
                }
                Err(_) => return None,
            };
            let mut header = [0; HEADER];
            file.read_exact(&mut header).ok()?;
            if &header[..8] != MAGIC {
                return None;
            }
            if &header[12..44] == digest {
                return Some(Slot {
                    path,
                    _pins: pins,
                    entry: Some((file, header)),
                });
            }
            if create {
                let modified = file.metadata().ok()?.modified().ok()?;
                if victim.as_ref().is_none_or(|(age, _)| modified < *age) {
                    victim = Some((modified, path));
                }
            }
            index = index.wrapping_add(step);
        }
        let (_, path) = victim?;
        // Only the writer reaches this path. Recheck the oldest candidate
        // before replacing it, keeping files without our signature intact.
        let mut file = open_plain_file(&path, false, false).ok()?;
        let mut header = [0; HEADER];
        file.read_exact(&mut header).ok()?;
        if &header[..8] != MAGIC {
            return None;
        }
        Some(Slot {
            path,
            _pins: pins,
            entry: Some((file, header)),
        })
    }

    fn load(&self, project: &Path) -> Option<RgbaImage> {
        let slot = self.slot(project, false)?;
        let (mut file, header) = slot.entry?;
        let integer = |at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        if &header[..8] != MAGIC
            || integer(8) != VERSION
            || &header[12..44] != self.digest.as_bytes()
            || integer(44) != self.edge
        {
            return None;
        }
        let (width, height) = (integer(48), integer(52));
        if width.min(height) == 0 || width.max(height) > self.edge {
            return None;
        }
        let length = (width * height * 4) as usize;
        if file.metadata().ok()?.len() != (HEADER + length) as u64 {
            return None;
        }
        let mut pixels = vec![0; length];
        file.read_exact(&mut pixels).ok()?;
        if &header[56..] != blake3::hash(&pixels).as_bytes() {
            return None;
        }
        RgbaImage::from_raw(width, height, pixels)
    }

    fn store(&self, project: &Path, image: &RgbaImage) -> Option<()> {
        if image.width().min(image.height()) == 0 || image.width().max(image.height()) > self.edge {
            return None;
        }
        let pixels = image.as_raw();
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(MAGIC);
        header[8..12].copy_from_slice(&VERSION.to_le_bytes());
        header[12..44].copy_from_slice(self.digest.as_bytes());
        header[44..48].copy_from_slice(&self.edge.to_le_bytes());
        header[48..52].copy_from_slice(&image.width().to_le_bytes());
        header[52..56].copy_from_slice(&image.height().to_le_bytes());
        header[56..].copy_from_slice(blake3::hash(pixels).as_bytes());
        // Only workers publish. Reserve and replace atomically so a crash
        // cannot expose a partial slot or mutate a hard-linked source file.
        static PUBLISH: Mutex<()> = Mutex::new(());
        let _guard = PUBLISH.lock().ok()?;
        let slot = self.slot(project, true)?;
        let replace = slot.entry.is_some();
        drop(slot.entry);
        let scratch = me_project::StagingDir::new(slot.path.parent()?).ok()?;
        let temp = scratch.path().join("thumbnail");
        let mut file = File::create_new(&temp).ok()?;
        file.write_all(&header).ok()?;
        file.write_all(pixels).ok()?;
        drop(file);
        if replace {
            fs::rename(&temp, &slot.path).ok()
        } else {
            me_project::rename_exclusive(&temp, &slot.path).ok()
        }
    }
}

pub(super) struct Input {
    project: PathBuf,
    key: Key,
    pub(super) bytes: Vec<u8>,
    pub(super) format: ImageFormat,
}

impl Input {
    pub(super) fn read(
        root: &Path,
        path: &Path,
        edge: u32,
        cancelled: impl Fn() -> bool,
    ) -> Option<Self> {
        if !(1..=MAX_EDGE).contains(&edge) || cancelled() {
            return None;
        }
        let project = to_verbatim_fs_path(root).ok()?;
        let path = to_verbatim_fs_path(path).ok()?;
        let relative = path.strip_prefix(&project).ok()?;
        let mut parent = project.clone();
        let mut pins = vec![pin_plain_directory(&parent).ok()?];
        for component in relative.parent()?.components() {
            let Component::Normal(name) = component else {
                return None;
            };
            parent.push(name);
            pins.push(pin_plain_directory(&parent).ok()?);
        }
        let mut file = open_plain_file(&path, false, false).ok()?;
        let length = file.metadata().ok()?.len();
        if !eligible_size(length) {
            return None;
        }
        let mut bytes = Vec::with_capacity(length as usize);
        let mut buffer = [0_u8; 64 * 1024];
        while !cancelled() {
            let count = file.read(&mut buffer).ok()?;
            if count == 0 {
                break;
            }
            if bytes.len() as u64 + count as u64 > MAX_SOURCE {
                return None;
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        if cancelled() || bytes.len() as u64 != length {
            return None;
        }
        let format = ImageFormat::from_path(&path).ok()?;
        // A large, highly compressible PNG is still expensive to decode.
        if length < ENCODED_THRESHOLD {
            let (width, height) =
                image::ImageReader::with_format(Cursor::new(bytes.as_slice()), format)
                    .into_dimensions()
                    .ok()?;
            if width.max(height) < DECODED_EDGE {
                return None;
            }
        }
        let key = Key::new(&bytes, format, edge)?;
        Some(Self {
            project,
            key,
            bytes,
            format,
        })
    }

    pub(super) fn cached(&self) -> Option<RgbaImage> {
        self.key.load(&self.project)
    }

    pub(super) fn store(&self, image: &RgbaImage) -> bool {
        self.key.store(&self.project, image).is_some()
    }
}

#[cfg(test)]
mod tests;
