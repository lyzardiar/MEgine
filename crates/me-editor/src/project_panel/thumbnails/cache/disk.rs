//! A bounded disk cache for native, non-sliced Project images. Every slot is optional.
use image::{ImageFormat, RgbaImage};
use me_project::{cache_paths::to_verbatim_fs_path, open_plain_file, pin_plain_directory};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{Cursor, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"METHUMBD";
const VERSION: u32 = 1;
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
        // 256 slots, each at most 160×160 RGBA plus its header. A collision evicts
        // one derived entry. A full key comparison is still required on every read.
        let path = dir.join(format!("{:02x}.bin", self.digest.as_bytes()[0]));
        Some(Slot { path, _pins: pins })
    }

    fn load(&self, project: &Path) -> Option<RgbaImage> {
        let slot = self.slot(project, false)?;
        let mut file = open_plain_file(&slot.path, false, false).ok()?;
        let mut header = [0_u8; HEADER];
        file.read_exact(&mut header).ok()?;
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
        let slot = self.slot(project, true)?;
        let mut file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&slot.path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let mut file = open_plain_file(&slot.path, true, false).ok()?;
                let mut signature = [0; 8];
                file.read_exact(&mut signature).ok()?;
                if &signature != MAGIC {
                    return None;
                }
                // Verify ownership on the same handle we write. Never unlink a slot.
                file.seek(SeekFrom::Start(0)).ok()?;
                file
            }
            Err(_) => return None,
        };
        let pixels = image.as_raw();
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(MAGIC);
        header[8..12].copy_from_slice(&VERSION.to_le_bytes());
        header[12..44].copy_from_slice(self.digest.as_bytes());
        header[44..48].copy_from_slice(&self.edge.to_le_bytes());
        header[48..52].copy_from_slice(&image.width().to_le_bytes());
        header[52..56].copy_from_slice(&image.height().to_le_bytes());
        header[56..].copy_from_slice(blake3::hash(pixels).as_bytes());
        file.write_all(&header).ok()?;
        file.write_all(pixels).ok()?;
        file.set_len((HEADER + pixels.len()) as u64).ok()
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
