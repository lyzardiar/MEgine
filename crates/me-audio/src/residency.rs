use crate::{AudioError, decoder::Decoder, streaming::STREAM_READAHEAD_BYTES};
use kira::Frame;
use kira::sound::static_sound::StaticSoundData;
use me_asset::{AudioClipHeader, AudioLoadType};
use me_base::AssetGuid;
use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::hash::Hash;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use symphonia::core::io::MediaSource;

pub(crate) struct Lru<K, V> {
    entries: HashMap<K, (V, usize)>,
    order: VecDeque<K>,
    pub bytes: usize,
    max_bytes: usize,
    max_entries: usize,
}

impl<K: Clone + Eq + Hash, V: Clone> Lru<K, V> {
    pub fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), bytes: 0, max_bytes, max_entries }
    }

    pub fn len(&self) -> usize { self.entries.len() }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        let (value, _) = self.entries.get(key)?;
        self.order.retain(|other| other != key);
        self.order.push_back(key.clone());
        Some(value.clone())
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        self.remove(&key);
        if bytes > self.max_bytes || self.max_entries == 0 { return; }
        self.bytes += bytes;
        self.order.push_back(key.clone());
        self.entries.insert(key, (value, bytes));
        self.trim();
    }

    pub fn remove(&mut self, key: &K) {
        if let Some((_, bytes)) = self.entries.remove(key) {
            self.bytes -= bytes;
            self.order.retain(|other| other != key);
        }
    }

    pub fn set_limits(&mut self, bytes: usize, entries: usize) {
        self.max_bytes = bytes;
        self.max_entries = entries;
        self.trim();
    }

    fn trim(&mut self) {
        while self.bytes > self.max_bytes || self.entries.len() > self.max_entries {
            let key = self.order.pop_front().expect("LRU order and entries agree");
            self.bytes -= self.entries.remove(&key).unwrap().1;
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioFileClip {
    pub header: Arc<AudioClipHeader>,
    pub path: PathBuf,
    pub payload_offset: u64,
    #[cfg(target_os = "android")]
    apk_file: Option<Arc<File>>,
}

impl AudioFileClip {
    pub fn new(header: impl Into<Arc<AudioClipHeader>>, path: impl Into<PathBuf>, payload_offset: u64) -> Self {
        Self { header: header.into(), path: path.into(), payload_offset,
            #[cfg(target_os = "android")]
            apk_file: None,
        }
    }

    #[cfg(target_os = "android")]
    pub fn from_apk(header: AudioClipHeader, path: &str, file: File, payload_offset: u64) -> Self {
        Self { header: Arc::new(header), path: path.into(), payload_offset, apk_file: Some(Arc::new(file)) }
    }

    pub(crate) fn open(&self, read_bytes: Arc<AtomicU64>, open_files: Arc<AtomicU64>, buffered: bool, voice_bytes: Option<Arc<AtomicU64>>, trace: Option<StreamReadTrace>) -> Result<RegionFileReader, AudioError> {
        let open = || {
            #[cfg(target_os = "android")]
            if let Some(file) = &self.apk_file {
                return RegionFileReader::from_file(file.try_clone()?, self.payload_offset, self.header.payload_byte_len, read_bytes, open_files, buffered, voice_bytes, trace);
            }
            RegionFileReader::open(&self.path, self.payload_offset, self.header.payload_byte_len, read_bytes, open_files, buffered, voice_bytes, trace)
        };
        open()
            .map_err(|error| AudioError::StreamOpenFailed { clip_id: self.header.guid.to_string(), reason: error.to_string() })
    }
}

pub(crate) type StreamReadTrace = Arc<std::sync::Mutex<Vec<[u64; 2]>>>;

/// Restricts every seek/read to the registered payload. The producer owns this reader;
/// dropping its decoder under the slot lock closes the underlying handle in the caller.
pub(crate) struct RegionFileReader {
    reader: BufReader<CountedFile>,
    start: u64,
    len: u64,
    pos: u64,
}

struct CountedFile {
    file: File,
    bytes: Arc<AtomicU64>,
    open_files: Arc<AtomicU64>,
    voice_bytes: Option<Arc<AtomicU64>>,
    start: u64,
    end: u64,
    position: u64,
    trace: Option<StreamReadTrace>,
}

impl Drop for CountedFile {
    fn drop(&mut self) { self.open_files.fetch_sub(1, Ordering::Relaxed); }
}

impl Read for CountedFile {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let limit = (self.end - self.position).min(output.len() as u64) as usize;
        #[cfg(target_os = "android")]
        let count = std::os::unix::fs::FileExt::read_at(&self.file, &mut output[..limit], self.position)?;
        #[cfg(not(target_os = "android"))]
        let count = self.file.read(&mut output[..limit])?;
        if count != 0 && let Some(trace) = &self.trace {
            // The report detects truncation by reconciling these entries with the byte counter.
            let mut ranges = trace.lock().unwrap();
            if ranges.len() < 4096 { ranges.push([self.position - self.start, count as u64]); }
        }
        self.position += count as u64;
        self.bytes.fetch_add(count as u64, Ordering::Relaxed);
        if let Some(bytes) = &self.voice_bytes { bytes.fetch_add(count as u64, Ordering::Relaxed); }
        Ok(count)
    }
}

impl Seek for CountedFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        #[cfg(target_os = "android")]
        let pos = match from {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.end.checked_add_signed(offset),
        }.filter(|position| (self.start..=self.end).contains(position))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek outside APK audio payload"))?;
        #[cfg(not(target_os = "android"))]
        let pos = self.file.seek(from)?;
        self.position = pos;
        Ok(pos)
    }
}

impl RegionFileReader {
    fn open(path: &Path, start: u64, len: u64, bytes: Arc<AtomicU64>, open_files: Arc<AtomicU64>, buffered: bool, voice_bytes: Option<Arc<AtomicU64>>, trace: Option<StreamReadTrace>) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0x7);
        }
        Self::from_file(options.open(path)?, start, len, bytes, open_files, buffered, voice_bytes, trace)
    }

    fn from_file(file: File, start: u64, len: u64, bytes: Arc<AtomicU64>, open_files: Arc<AtomicU64>, buffered: bool, voice_bytes: Option<Arc<AtomicU64>>, trace: Option<StreamReadTrace>) -> io::Result<Self> {
        let file_len = file.metadata()?.len();
        let end = start.checked_add(len).filter(|end| *end <= file_len)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "audio payload exceeds file length"))?;
        #[cfg(not(target_os = "android"))]
        let file = { let mut file = file; file.seek(SeekFrom::Start(start))?; file };
        open_files.fetch_add(1, Ordering::Relaxed);
        let reader = BufReader::with_capacity(if buffered { STREAM_READAHEAD_BYTES } else { 0 }, CountedFile { file, bytes, open_files, voice_bytes, start, end, position: start, trace });
        Ok(Self { reader, start, len, pos: 0 })
    }
}

impl Read for RegionFileReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = self.reader.read(out)?;
        self.pos += count as u64;
        Ok(count)
    }
}

impl Seek for RegionFileReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target = match from {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::End(pos) => self.len.checked_add_signed(pos),
            SeekFrom::Current(pos) => self.pos.checked_add_signed(pos),
        }.filter(|pos| *pos <= self.len).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek outside audio payload"))?;
        if let Ok(relative) = i64::try_from(i128::from(target) - i128::from(self.pos)) {
            self.reader.seek_relative(relative)?;
        } else {
            self.reader.seek(SeekFrom::Start(self.start + target))?;
        }
        self.pos = target;
        Ok(target)
    }
}

impl MediaSource for RegionFileReader {
    fn is_seekable(&self) -> bool { true }
    fn byte_len(&self) -> Option<u64> { Some(self.len) }
}

pub(crate) struct SharedBytesCursor(pub Cursor<Arc<[u8]>>);

impl Read for SharedBytesCursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> { self.0.read(out) }
}

impl Seek for SharedBytesCursor {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let len = self.0.get_ref().len() as u64;
        let pos = match from {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::End(pos) => len.checked_add_signed(pos),
            SeekFrom::Current(pos) => self.0.position().checked_add_signed(pos),
        }.filter(|pos| *pos <= len).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek outside audio payload"))?;
        self.0.set_position(pos);
        Ok(pos)
    }
}

impl MediaSource for SharedBytesCursor {
    fn is_seekable(&self) -> bool { true }
    fn byte_len(&self) -> Option<u64> { Some(self.0.get_ref().len() as u64) }
}

#[derive(Clone)]
pub(crate) enum Clip {
    Static(StaticSoundData),
    File(AudioFileClip, Option<Arc<[u8]>>),
}

impl Clip {
    pub fn load_type(&self) -> AudioLoadType {
        match self { Self::Static(_) => AudioLoadType::DecompressOnLoad, Self::File(file, _) => file.header.load_type }
    }

    pub fn sample_rate(&self) -> u32 {
        match self { Self::Static(data) => data.sample_rate, Self::File(file, _) => file.header.sample_rate_hz }
    }

    pub fn frames(&self) -> u64 {
        match self { Self::Static(data) => data.num_frames() as u64, Self::File(file, _) => file.header.total_frames }
    }
}

pub(crate) struct Residency {
    pub static_pcm: Lru<StaticKey, StaticSoundData>,
    pub compressed: Lru<AssetGuid, Arc<[u8]>>,
    pub assets: HashMap<AssetGuid, AudioFileClip>,
    pub file_bytes: Arc<AtomicU64>,
    pub open_files: Arc<AtomicU64>,
}

impl Default for Residency {
    fn default() -> Self {
        Self {
            static_pcm: Lru::new(64 << 20, 256),
            compressed: Lru::new(16 << 20, 128), assets: HashMap::new(),
            file_bytes: Arc::default(), open_files: Arc::default(),
        }
    }
}

impl Residency {
    pub fn resolve(&mut self, guid: AssetGuid) -> Result<Clip, AudioError> {
        let file = self.assets.get(&guid).cloned().ok_or_else(|| AudioError::AssetNotLoaded { clip_id: guid.to_string() })?;
        match file.header.load_type {
            AudioLoadType::Streaming => Ok(Clip::File(file, None)),
            AudioLoadType::CompressedInMemory => {
                let bytes = if let Some(bytes) = self.compressed.get(&guid) { bytes } else {
                    let mut reader = file.open(self.file_bytes.clone(), self.open_files.clone(), false, None, None)?;
                    let bytes = read_exact_vec(&mut reader, file.header.payload_byte_len, 256 << 20)
                        .map_err(|reason| AudioError::StreamOpenFailed { clip_id: guid.to_string(), reason })?;
                    let bytes: Arc<[u8]> = bytes.into();
                    self.compressed.insert(guid, bytes.clone(), bytes.len());
                    bytes
                };
                Ok(Clip::File(file, Some(bytes)))
            }
            AudioLoadType::DecompressOnLoad => {
                if let Some(data) = self.static_pcm.get(&StaticKey::Asset(guid)) { return Ok(Clip::Static(data)); }
                let data = Decoder::load_static(&file, self.file_bytes.clone(), self.open_files.clone())?;
                self.insert_static(StaticKey::Asset(guid), data.clone());
                Ok(Clip::Static(data))
            }
        }
    }

    pub fn invalidate(&mut self, guid: AssetGuid) {
        self.static_pcm.remove(&StaticKey::Asset(guid));
        self.compressed.remove(&guid);
    }

    pub fn set_static_limits(&mut self, bytes: usize, entries: usize) { self.static_pcm.set_limits(bytes, entries); }
    pub fn trim_unused(&mut self) {
        self.static_pcm.clear();
        self.compressed.clear();
    }

    pub fn cached_bytes(&self) -> usize { self.static_pcm.bytes }
    pub fn cached_count(&self) -> usize { self.static_pcm.len() }

    pub fn insert_static(&mut self, key: StaticKey, data: StaticSoundData) {
        let bytes = std::mem::size_of_val(&*data.frames);
        self.static_pcm.insert(key, data, bytes);
    }
}

impl<V: Clone> Lru<StaticKey, V> {
    pub fn peek_by(&self, key: StaticKeyRef<'_>) -> Option<&V> {
        let lookup: &dyn StaticKeyBorrow = &key;
        self.entries.get(lookup).map(|(value, _)| value)
    }

    pub fn get_by(&mut self, key: StaticKeyRef<'_>) -> Option<V> {
        let lookup: &dyn StaticKeyBorrow = &key;
        let (owned, (value, _)) = self.entries.get_key_value(lookup)?;
        let value = value.clone();
        if self.order.back().is_none_or(|back| back.as_key() != key) {
            let owned = owned.clone();
            self.order.retain(|other| other.as_key() != key);
            self.order.push_back(owned);
        }
        Some(value)
    }
}

#[derive(Clone)]
pub(crate) enum StaticKey { Name(String), Asset(AssetGuid) }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum StaticKeyRef<'a> { Name(&'a str), Asset(AssetGuid) }

pub(crate) trait StaticKeyBorrow {
    fn as_key(&self) -> StaticKeyRef<'_>;
}

impl StaticKeyBorrow for StaticKey {
    fn as_key(&self) -> StaticKeyRef<'_> {
        match self {
            Self::Name(name) => StaticKeyRef::Name(name.as_str()),
            Self::Asset(guid) => StaticKeyRef::Asset(*guid),
        }
    }
}

impl StaticKeyBorrow for StaticKeyRef<'_> {
    fn as_key(&self) -> StaticKeyRef<'_> { *self }
}

impl<'a> std::borrow::Borrow<dyn StaticKeyBorrow + 'a> for StaticKey {
    fn borrow(&self) -> &(dyn StaticKeyBorrow + 'a) { self }
}

impl PartialEq for dyn StaticKeyBorrow + '_ {
    fn eq(&self, other: &Self) -> bool { self.as_key() == other.as_key() }
}

impl Eq for dyn StaticKeyBorrow + '_ {}

impl Hash for dyn StaticKeyBorrow + '_ {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) { self.as_key().hash(state); }
}

impl PartialEq for StaticKey {
    fn eq(&self, other: &Self) -> bool { self.as_key() == other.as_key() }
}

impl Eq for StaticKey {}

impl Hash for StaticKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) { self.as_key().hash(state); }
}

pub(crate) fn read_exact_vec(reader: &mut impl Read, bytes: u64, limit: u64) -> Result<Vec<u8>, String> {
    let size = usize::try_from(bytes).ok().filter(|_| bytes <= limit).ok_or_else(|| "audio residency size limit exceeded".to_string())?;
    let mut data = vec![0; size];
    reader.read_exact(&mut data).map_err(|err| err.to_string())?;
    Ok(data)
}

pub(crate) fn pcm_frame(samples: &[u8], channels: usize, float: bool) -> Result<Frame, String> {
    let sample = |i| {
        if float {
            let value = f32::from_le_bytes(samples[i..i + 4].try_into().unwrap());
            value.is_finite().then_some(value.clamp(-1.0, 1.0)).ok_or_else(|| "non-finite PCM sample".to_string())
        } else {
            Ok(i16::from_le_bytes(samples[i..i + 2].try_into().unwrap()) as f32 / 32768.0)
        }
    };
    let left = sample(0)?;
    Ok(Frame::new(left, if channels == 1 { left } else { sample(if float { 4 } else { 2 })? }))
}
