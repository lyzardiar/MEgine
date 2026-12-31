use super::*;
#[path = "native_codecs_tests.rs"] mod native_codecs;
use crate::{AudioAssetIndex, audio_stream_path, resolve_audio_backing};
use std::io::{Cursor, SeekFrom};
use symphonia::core::{checksum::Crc32, io::Monitor};

const OGG: &[u8] = include_bytes!("../../../tests/fixtures/bgm_horizon_stream.ogg");
const OGG_META: &[u8] = include_bytes!("../../../tests/fixtures/bgm_horizon_stream.ogg.meta");

struct Fixture {
    _sandbox: me_project::StagingDir,
    root: PathBuf,
    cache: CookCache,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path().canonicalize().unwrap();
        fs::create_dir(root.join("assets")).unwrap();
        let cache = CookCache::new(root.join("Library/Cache"), 1 << 30).unwrap();
        Self { _sandbox: sandbox, root, cache }
    }

    fn source(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root.join("assets").join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

fn append_chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 != 0 { out.push(0); }
}

fn wave(tag: u16, bits: u16, channels: u16, rate: u32, data: &[u8], extra: &[u8]) -> Vec<u8> {
    let align = channels * (bits / 8);
    let mut fmt = Vec::new();
    for word in [tag, channels] { fmt.extend_from_slice(&word.to_le_bytes()); }
    for dword in [rate, rate * u32::from(align)] { fmt.extend_from_slice(&dword.to_le_bytes()); }
    for word in [align, bits] { fmt.extend_from_slice(&word.to_le_bytes()); }
    fmt.extend_from_slice(extra);
    let mut wave = b"RIFF\0\0\0\0WAVE".to_vec();
    append_chunk(&mut wave, b"JUNK", b"pad");
    append_chunk(&mut wave, b"fmt ", &fmt);
    append_chunk(&mut wave, b"data", data);
    let size = (wave.len() - 8) as u32;
    wave[4..8].copy_from_slice(&size.to_le_bytes());
    wave
}

fn float_pcm(clip: &CookedAudioClip) -> Vec<f32> {
    let data = fs::read(&clip.path).unwrap();
    assert_eq!(&data[..8], b"MECOOK02");
    assert_eq!(&data[8..40], blake3::hash(&data[40..]).as_bytes());
    let offset = 44 + u32::from_le_bytes(data[40..44].try_into().unwrap()) as usize;
    assert_eq!(offset as u64, clip.payload_offset);
    assert_eq!(load_cooked_audio_header(&clip.path).unwrap(), *clip);
    let raw = zstd::stream::decode_all(&data[offset..]).unwrap();
    raw.chunks_exact(4).map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap())).collect()
}

#[test]
fn portable_audio_uses_raw_bounded_payload_for_each_load_type() {
    let f = Fixture::new();
    let path = f.source("mobile.wav", &wave(1, 16, 1, 48_000, &[0, 0, 0, 64, 0, 128, 0, 0], &[]));
    for load_type in [AudioLoadType::DecompressOnLoad, AudioLoadType::CompressedInMemory, AudioLoadType::Streaming] {
        let mut meta = AssetMeta::for_path("assets/mobile.wav", ImporterKind::Audio);
        meta.audio.load_type = load_type;
        let clip = cook_audio_portable(&f.cache, &path, &meta).unwrap();
        let bytes = fs::read(&clip.path).unwrap();
        assert_eq!(&bytes[..8], b"MECOOK2R");
        let (header, offset) = read_portable_audio_header(&mut Cursor::new(&bytes), bytes.len() as u64).unwrap();
        assert_eq!(header, clip.header);
        assert_eq!(offset, clip.payload_offset);
        assert_eq!(header.payload_compression, AudioPayloadCompression::None);
        assert_eq!(header.total_frames, 4);
        assert_eq!(header.payload_byte_len, if load_type == AudioLoadType::DecompressOnLoad { 16 } else { 8 });
        assert_eq!(cook_audio_portable(&f.cache, &path, &meta).unwrap(), clip);
        assert!(load_cooked_audio_header(&clip.path).is_err());
    }
}

#[test]
fn four_wav_encodings_roundtrip_and_extensible_pcm() {
    let f = Fixture::new();
    let formats = [
        (1, 8, AudioSourceFormat::WavPcmU8, vec![0, 128, 255], vec![-1.0, 0.0, 127. / 128.]),
        (1, 16, AudioSourceFormat::WavPcmS16Le, [-32768i16, 0, 16384].into_iter().flat_map(i16::to_le_bytes).collect(), vec![-1., 0., 0.5]),
        (1, 24, AudioSourceFormat::WavPcmS24Le, vec![0, 0, 128, 0, 0, 0, 0, 0, 64], vec![-1., 0., 0.5]),
        (3, 32, AudioSourceFormat::WavFloatF32Le, [-2.0f32, 0.0, 2.0].into_iter().flat_map(f32::to_le_bytes).collect(), vec![-1., 0., 1.]),
    ];
    for (tag, bits, format, samples, expected) in formats {
        let name = format!("wav-{bits}.WAV");
        let path = f.source(&name, &wave(tag, bits, 1, 48_000, &samples, &[]));
        let (meta, clip) = import_audio(&f.cache, &path, &format!("assets/{name}")).unwrap();
        assert_eq!(meta.audio, AudioImportSettings::default());
        assert_eq!(clip.header.source_format, format);
        assert_eq!((clip.header.total_frames, clip.header.sample_rate_hz, clip.header.linear_peak), (3, 48_000, 1.));
        assert_eq!(clip.header.peak_dbfs, 0.);
        assert_eq!(clip.header.encoding, AudioPayloadEncoding::PcmF32Le);
        assert_eq!(clip.header.payload_compression, AudioPayloadCompression::Zstd);
        assert!(clip.header.seek_table.is_empty());
        assert_eq!(float_pcm(&clip), expected);
    }

    let mut ext = vec![22, 0, 24, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
    let path = f.source("extensible.wav", &wave(0xfffe, 24, 1, 8_000, &[0, 0, 64], &ext));
    let (_, clip) = import_audio(&f.cache, &path, "assets/extensible.wav").unwrap();
    assert_eq!(float_pcm(&clip), [0.5]);
    ext[2] = 20;
    let invalid = f.source("valid-bits.wav", &wave(0xfffe, 24, 1, 8_000, &[0, 0, 64], &ext));
    assert!(matches!(probe_audio_file(&invalid), Err(AssetError::AudioImport(AudioImportError::UnsupportedWavEncoding { format_tag: 0xfffe, .. }))));
}

#[test]
fn authored_mono_settings_and_guid_survive_move_and_content_changes() {
    let f = Fixture::new();
    let samples = [16384i16.to_le_bytes(), (-8192i16).to_le_bytes()].concat().repeat(AUDIO_SEEK_CHUNK_FRAMES + 1);
    let path = f.source("stereo.wav", &wave(1, 16, 2, 44_100, &samples, &[]));
    let mut meta = AssetMeta::for_path("author identity", ImporterKind::Audio);
    meta.audio = AudioImportSettings { load_type: AudioLoadType::CompressedInMemory, force_to_mono: true, preload_audio_data: false };
    meta.write(&path).unwrap();
    let authored = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    let (imported, clip) = import_audio(&f.cache, &path, "assets/stereo.wav").unwrap();
    assert_eq!(imported.guid, meta.guid);
    assert_eq!(imported.audio, meta.audio);
    assert_eq!((clip.header.source_channels, clip.header.effective_channels, clip.header.linear_peak), (2, 1, 0.125));
    assert!((clip.header.peak_dbfs + 18.0618).abs() < 1e-4);
    assert_eq!(clip.header.encoding, AudioPayloadEncoding::ZstdChunkedPcmI16Le);
    assert_eq!(clip.header.seek_table.iter().map(|p| p.frame_count).collect::<Vec<_>>(), [4096, 1]);
    let mut file = File::open(&clip.path).unwrap();
    for point in &clip.header.seek_table {
        file.seek(SeekFrom::Start(clip.payload_offset + point.byte_offset)).unwrap();
        let mut block = vec![0; point.byte_len as usize];
        file.read_exact(&mut block).unwrap();
        let raw = zstd::bulk::decompress(&block, point.frame_count as usize * 2).unwrap();
        assert!(raw.chunks_exact(2).all(|sample| sample == 4096i16.to_le_bytes()));
    }

    let modified = fs::metadata(&clip.path).unwrap().modified().unwrap();
    let moved = path.with_file_name("moved.wav");
    fs::rename(&path, &moved).unwrap();
    fs::rename(AssetMeta::sidecar_path(&path), AssetMeta::sidecar_path(&moved)).unwrap();
    let (_, warm) = import_audio(&f.cache, &moved, "assets/moved.wav").unwrap();
    assert_eq!(warm.path, clip.path);
    assert_eq!(fs::metadata(&warm.path).unwrap().modified().unwrap(), modified);
    let index = AudioAssetIndex::scan(&f.root).unwrap();
    assert_eq!(index.resolve(meta.guid, "assets/stereo.wav").unwrap().path, moved);
    assert_eq!(index.resolve_backing(meta.guid).unwrap(), warm);
    assert!(index.resolve(AssetGuid::from_hash(b"different"), "assets/moved.wav").is_err());

    fs::write(&moved, wave(1, 16, 2, 44_100, &[0; 8], &[])).unwrap();
    let (changed, cooked) = import_audio(&f.cache, &moved, "assets/moved.wav").unwrap();
    assert_eq!((changed.guid, changed.audio), (meta.guid, meta.audio));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), authored);
    assert_ne!(cooked.path, clip.path);
    assert_eq!(resolve_audio_backing(&f.root, meta.guid).unwrap(), cooked);
}

#[test]
fn initial_load_type_boundaries_and_streaming_pcm_width() {
    use AudioLoadType::*;
    assert_eq!(AudioImportSettings::for_source(131_072, 8_000).load_type, DecompressOnLoad);
    assert_eq!(AudioImportSettings::for_source(131_073, 8_000).load_type, Streaming);
    assert_eq!(AudioImportSettings::for_source(240_000, 48_000).load_type, DecompressOnLoad);
    assert_eq!(AudioImportSettings::for_source(240_001, 48_000).load_type, Streaming);
    let f = Fixture::new();
    let path = f.source("long.wav", &wave(1, 8, 1, 8_000, &vec![128; 131_073], &[]));
    let (meta, wide) = import_audio(&f.cache, &path, "assets/long.wav").unwrap();
    assert_eq!(meta.audio.load_type, Streaming);
    assert_eq!(wide.header.encoding, AudioPayloadEncoding::PcmI16Le);
    assert_eq!(wide.header.payload_byte_len, 262_146);
    assert_eq!(wide.header.peak_dbfs, -120.0);

    let path = f.source("wide.wav", &wave(1, 24, 1, 48_000, &[0, 0, 64], &[]));
    let clip = cook_audio(&f.cache, &path, &meta).unwrap();
    assert_eq!(clip.header.encoding, AudioPayloadEncoding::PcmF32Le);
    assert_eq!(clip.header.payload_byte_len, 4);
    let data = fs::read(&clip.path).unwrap();
    assert_eq!(&data[clip.payload_offset as usize..], &0.5f32.to_le_bytes());
}

#[test]
fn original_vorbis_roundtrips_as_stream_payload_and_mounts_by_guid() {
    let f = Fixture::new();
    let path = f.source("bgm.ogg", OGG);
    fs::write(AssetMeta::sidecar_path(&path), OGG_META).unwrap();
    let (meta, cooked) = import_audio(&f.cache, &path, "assets/bgm.ogg").unwrap();
    let header = &cooked.header;
    assert_eq!((header.total_frames, header.sample_rate_hz, header.source_channels), (3_072_000, 48_000, 2));
    assert_eq!(header.duration_sec, 64.0);
    assert_eq!(header.payload_compression, AudioPayloadCompression::None);
    assert_eq!(header.encoding, AudioPayloadEncoding::OggVorbis);
    assert!((-3.50..=-2.50).contains(&header.peak_dbfs));
    assert_eq!(header.seek_table.len(), 64);
    assert_eq!(header.ogg_setup_byte_len, 4_291);
    assert_eq!(header.seek_table.iter().map(|entry| u64::from(entry.frame_count)).sum::<u64>(), header.total_frames);
    let bytes = fs::read(&cooked.path).unwrap();
    assert_eq!(&bytes[8..40], blake3::hash(&bytes[40..]).as_bytes());
    assert_eq!(&bytes[cooked.payload_offset as usize..], OGG);
    let mut header_only = Cursor::new(&bytes[..cooked.payload_offset as usize]);
    let (decoded, offset) = envelope::read_header(&mut header_only, bytes.len() as u64).unwrap();
    assert_eq!((&decoded, offset, header_only.position()), (header, cooked.payload_offset, cooked.payload_offset));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), OGG_META);
    assert_eq!(resolve_audio_backing(&f.root, meta.guid).unwrap(), cooked);

    let package = Fixture::new();
    let target = audio_stream_path(&package.root, meta.guid);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::copy(&cooked.path, &target).unwrap();
    let mut file = OpenOptions::new().write(true).open(&target).unwrap();
    file.seek(SeekFrom::Start(cooked.payload_offset + 7)).unwrap();
    file.write_all(&[255]).unwrap();
    drop(file);
    let clip = resolve_audio_backing(&package.root, meta.guid).unwrap();
    println!("Vorbis frames={} peak_dbfs={:.4} seek_points={} payload_bytes={} header_read_bytes={}",
        header.total_frames, header.peak_dbfs, header.seek_table.len(), OGG.len(), header_only.position());
    assert_eq!((clip.header, clip.payload_offset, clip.path), (cooked.header, cooked.payload_offset, target));
}

#[test]
fn vorbis_static_and_compressed_mono_keep_matching_frame_and_peak_truth() {
    let f = Fixture::new();
    let third_page = page_end(OGG, page_end(OGG, 0));
    let mut ogg = OGG[..page_end(OGG, third_page)].to_vec();
    ogg[third_page + 5] |= 4;
    update_crc(&mut ogg[third_page..]);
    let path = f.source("short.ogg", &ogg);
    let mut meta = AssetMeta::for_path("assets/short.ogg", ImporterKind::Audio);
    meta.audio.force_to_mono = true;
    let static_clip = cook_audio(&f.cache, &path, &meta).unwrap();
    let samples = float_pcm(&static_clip);
    assert_eq!(static_clip.header.effective_channels, 1);
    assert_eq!(samples.len() as u64, static_clip.header.total_frames);
    assert_eq!(samples.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs())), static_clip.header.linear_peak);
    meta.audio.load_type = AudioLoadType::CompressedInMemory;
    let compressed = cook_audio(&f.cache, &path, &meta).unwrap();
    assert_eq!(compressed.header.encoding, AudioPayloadEncoding::OggVorbis);
    assert_eq!(compressed.header.linear_peak, static_clip.header.linear_peak);
    let bytes = fs::read(&compressed.path).unwrap();
    assert_eq!(&bytes[compressed.payload_offset as usize..], ogg);
    assert_ne!(static_clip.path, compressed.path);
    assert_eq!(resolve_audio_backing(&f.root, meta.guid).unwrap(), compressed);
}

#[test]
fn unaligned_header_read_is_bounded_to_prefix_and_header() {
    let f = Fixture::new();
    let path = f.source("a.wav", &wave(1, 16, 1, 48_000, &[0; 12], &[]));
    let mut meta = AssetMeta::for_path("assets/a.wav", ImporterKind::Audio);
    meta.audio.load_type = AudioLoadType::Streaming;
    let cooked = cook_audio(&f.cache, &path, &meta).unwrap();
    let mut bytes = rkyv::util::AlignedVec::<16>::new();
    bytes.extend_from_slice(&fs::read(&cooked.path).unwrap());
    let offset = cooked.payload_offset as usize;
    assert_eq!((bytes[44..].as_ptr() as usize) % 8, 4);
    let mut input = Cursor::new(&bytes[..offset]);
    let (header, payload_offset) = envelope::read_header(&mut input, bytes.len() as u64).unwrap();
    assert_eq!(input.position(), offset as u64);
    assert_eq!((header, payload_offset), (cooked.header, cooked.payload_offset));
    assert!(matches!(envelope::read_header(&mut Cursor::new(&bytes[..]), bytes.len() as u64 - 1), Err(AssetError::CorruptCooked(_))));
    let mut corrupt = bytes;
    corrupt[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut input = Cursor::new(&corrupt[..]);
    assert!(matches!(envelope::read_header(&mut input, corrupt.len() as u64), Err(AssetError::CorruptCooked(_))));
    assert_eq!(input.position(), 44);
}

#[test]
fn async_mount_retries_after_cook_and_returns_a_file_region() {
    use crate::{AssetServer, AssetState, LoadedAsset};
    use std::{sync::Arc, time::{Duration, Instant}};
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let f = Fixture::new();
    let cache = CookCache::new(f.root.join("Library/Cache"), 1 << 30).unwrap();
    let mut server = AssetServer::new(Arc::new(me_platform::Vfs::new()), Arc::new(cache));
    let mut meta = AssetMeta::for_path("assets/late.wav", ImporterKind::Audio);
    meta.audio.load_type = AudioLoadType::Streaming;
    let handle = server.load_audio_async(&f.root, meta.guid);
    let completed = |server: &mut AssetServer| {
        let start = Instant::now();
        loop {
            server.drain_completed();
            if server.state(handle) != Some(AssetState::Loading) { return server.state(handle); }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    assert_eq!(completed(&mut server), Some(AssetState::Failed));
    let path = f.source("late.wav", &wave(1, 16, 1, 48_000, &[0; 8], &[]));
    let clip = cook_audio(&f.cache, &path, &meta).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(server.load_audio_async(&f.root, meta.guid), handle);
    assert_eq!(completed(&mut server), Some(AssetState::Ready));
    let Some(LoadedAsset::Audio(mounted)) = &server.get(handle).unwrap().payload else { panic!("missing audio file region"); };
    assert_eq!(**mounted, clip);
}

#[test]
fn shared_audio_reuses_the_pending_guid_slot_and_ignores_its_completion() {
    use crate::{AssetEvent, AssetServer, AssetState, LoadedAsset, SharedAudioClip};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let f = Fixture::new();
    let source = f.source("shared.wav", &wave(1, 16, 1, 48_000, &[0; 4096], &[]));
    let mut meta = AssetMeta::for_path("assets/shared.wav", ImporterKind::Audio);
    meta.audio.load_type = AudioLoadType::Streaming;
    let cooked = cook_audio(&f.cache, &source, &meta).unwrap();
    let shared = Arc::new(SharedAudioClip { header: Arc::new(cooked.header), path: cooked.path, payload_offset: cooked.payload_offset });
    let mut server = AssetServer::new(Arc::new(me_platform::Vfs::new()), Arc::new(f.cache));
    let pinned = server.load_audio_async(&f.root, meta.guid);
    let lease = server.lease_audio_ready(&f.root, shared.clone());
    assert_eq!(lease.handle(), pinned);
    assert_eq!(server.state(pinned), Some(AssetState::Ready));
    assert_eq!(server.stats().pending_slots, 0);
    assert_eq!(server.stats().pending_jobs, 1);

    let deadline = Instant::now() + Duration::from_secs(5);
    while server.stats().pending_jobs != 0 {
        server.drain_completed();
        assert!(Instant::now() < deadline, "stale audio job did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(matches!(&server.get(pinned).unwrap().payload, Some(LoadedAsset::SharedAudio(resident)) if Arc::ptr_eq(resident, &shared)));
    assert!(matches!(server.take_events().as_slice(), [AssetEvent::Modified(handle)] if *handle == pinned));
    drop(lease);
    assert_eq!(server.collect_unused(), 0);
}

#[test]
fn ready_only_shares_audio_headers_across_leases_and_reclaims_after_drop() {
    use crate::{AssetServer, AssetState, LoadedAsset, SharedAudioClip};
    use std::sync::Arc;

    let f = Fixture::new();
    let source = f.source("resident.wav", &wave(1, 16, 1, 48_000, &[0; 4096], &[]));
    let mut meta = AssetMeta::for_path("assets/resident.wav", ImporterKind::Audio);
    meta.audio.load_type = AudioLoadType::Streaming;
    let cooked = cook_audio(&f.cache, &source, &meta).unwrap();
    let header = Arc::new(cooked.header);
    let first = Arc::new(SharedAudioClip { header: header.clone(), path: cooked.path, payload_offset: cooked.payload_offset });
    let second = Arc::new((*first).clone());
    let mut server = AssetServer::ready_only();
    let lease = server.lease_audio_ready(&f.root, first.clone());
    let replacement = server.lease_audio_ready(&f.root, second.clone());
    let other = server.lease_audio_ready(&f.root.join("other"), first.clone());
    assert_eq!(lease.handle(), replacement.handle());
    assert_ne!(other.handle(), replacement.handle());
    assert!(matches!(&server.get(replacement.handle()).unwrap().payload, Some(LoadedAsset::SharedAudio(resident)) if Arc::ptr_eq(resident, &second) && Arc::ptr_eq(&resident.header, &header)));
    assert_eq!(server.stats().resident_payload_bytes, 2 * first.path.as_os_str().as_encoded_bytes().len() + std::mem::size_of_val(header.seek_table.as_slice()));
    assert_eq!(server.stats().pending_jobs, 0);
    assert_eq!(server.collect_unused(), 0);

    let retired = lease.handle();
    let active = other.handle();
    drop((lease, replacement));
    assert_eq!(server.collect_unused(), 1);
    assert_eq!(server.state(retired), None);
    assert_eq!(server.state(active), Some(AssetState::Ready));
}

fn page_end(bytes: &[u8], offset: usize) -> usize {
    let lacing = &bytes[offset + 27..offset + 27 + bytes[offset + 26] as usize];
    offset + 27 + lacing.len() + lacing.iter().map(|&value| value as usize).sum::<usize>()
}

fn update_crc(page: &mut [u8]) {
    page[22..26].fill(0);
    let mut crc = Crc32::new(0);
    crc.process_buf_bytes(page);
    page[22..26].copy_from_slice(&crc.crc().to_le_bytes());
}

fn invalid(f: &Fixture, name: &str, bytes: &[u8], check: impl FnOnce(AudioImportError) -> bool) {
    let path = f.source(name, bytes);
    let err = import_audio(&f.cache, &path, &format!("assets/{name}")).unwrap_err();
    let AssetError::AudioImport(error) = err else { panic!("{name}: {err}"); };
    assert!(check(error.clone()), "{name}: {error}");
    assert!(!AssetMeta::sidecar_path(&path).exists(), "{name} wrote a sidecar");
    assert_eq!(fs::read_dir(f.cache.root()).unwrap().count(), 0, "{name} wrote a Cook artifact");
}

#[test]
fn invalid_wav_rejections_are_precise_and_leave_no_artifacts() {
    use AudioImportError::*;
    let f = Fixture::new();
    invalid(&f, "unsupported.m4a", b"ID3!", |e| e == UnsupportedExtension { ext: "m4a".into() });
    invalid(&f, "mismatch.wav", b"OggS\0\0\0\0\0\0\0\0", |e| e == ContainerExtensionMismatch { ext: "wav".into(), detected: "OggS".into() });
    for magic in [b"RF64", b"BW64"] { invalid(&f, "large.wav", magic, |e| e == Rf64Unsupported); }
    for channels in [0, 6] {
        invalid(&f, "channels.wav", &wave(1, 16, channels, 48_000, &[0; 12], &[]), |e| e == UnsupportedChannelCount { channels });
    }
    for rate in [7_999, 96_001] {
        invalid(&f, "rate.wav", &wave(1, 16, 1, rate, &[0; 2], &[]), |e| e == UnsupportedSampleRate { sample_rate_hz: rate });
    }
    for (tag, bits) in [(0x11, 4), (1, 32), (3, 64)] {
        invalid(&f, "encoding.wav", &wave(tag, bits, 1, 48_000, &[0; 8], &[]),
            |e| e == UnsupportedWavEncoding { format_tag: tag, bits_per_sample: bits });
    }
    let mut truncated = wave(1, 16, 1, 48_000, &[0; 4], &[]);
    truncated.pop();
    invalid(&f, "truncated.wav", &truncated, |e| matches!(e, TruncatedData { .. }));
    invalid(&f, "misaligned.wav", &wave(1, 16, 2, 48_000, &[0; 3], &[]), |e| matches!(e, TruncatedData { .. }));
    invalid(&f, "empty.wav", &wave(1, 16, 1, 48_000, &[], &[]), |e| e == EmptyAudio);
    let data: Vec<_> = [0.0, f32::NAN, 0.25].into_iter().flat_map(f32::to_le_bytes).collect();
    invalid(&f, "nan.wav", &wave(3, 32, 1, 48_000, &data, &[]), |e| e == NonFiniteSample { frame_index: 1 });
}

#[test]
fn invalid_ogg_rejections_are_precise_and_leave_no_artifacts() {
    use AudioImportError::*;
    let f = Fixture::new();
    let mut opus = [0; 28].to_vec();
    opus[..4].copy_from_slice(b"OggS");
    opus[5] = 6;
    opus[26] = 1;
    opus[27] = 8;
    opus.extend_from_slice(b"OpusHead");
    update_crc(&mut opus);
    invalid(&f, "opus.ogg", &opus, |e| e == UnsupportedOggCodec { codec: "Opus".into() });

    let first_end = page_end(OGG, 0);
    let second_end = page_end(OGG, first_end);
    let mut chained = OGG.to_vec();
    chained.extend_from_slice(OGG);
    invalid(&f, "chained.ogg", &chained, |e| matches!(e, ChainedOrMultiplexedOgg { first_serial, second_serial } if first_serial == second_serial));
    let mut multi = OGG.to_vec();
    multi[first_end + 14] ^= 1;
    update_crc(&mut multi[first_end..second_end]);
    invalid(&f, "multi.ogg", &multi, |e| matches!(e, ChainedOrMultiplexedOgg { first_serial, second_serial } if first_serial != second_serial));
    let mut corrupt = OGG.to_vec();
    corrupt[second_end - 1] ^= 1;
    invalid(&f, "crc.ogg", &corrupt, |e| matches!(e, CorruptHeader { reason } if reason.contains("CRC")));
    let mut sequence = OGG.to_vec();
    sequence[first_end + 18] ^= 2;
    update_crc(&mut sequence[first_end..second_end]);
    invalid(&f, "sequence.ogg", &sequence, |e| matches!(e, CorruptHeader { reason } if reason.contains("sequence")));
    invalid(&f, "truncated.ogg", &OGG[..OGG.len() - 1], |e| matches!(e, TruncatedData { .. }));
    invalid(&f, "no-eos.ogg", &OGG[..page_end(OGG, second_end)], |e| matches!(e, TruncatedData { .. }));
}

#[cfg(any(windows, unix))]
#[test]
fn backing_rejects_an_external_directory_link() {
    let f = Fixture::new();
    let external = Fixture::new();
    let guid = AssetGuid::from_hash(b"audio redirect");
    let outside = audio_stream_path(&external.root, guid);
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::write(&outside, b"untrusted backing").unwrap();
    let link = f.root.join("Library/AudioStreams");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000).args(["/d", "/c", "mklink", "/J"])
            .arg(link.to_str().unwrap().trim_start_matches(r"\\?\")).arg(outside.parent().unwrap().to_str().unwrap().trim_start_matches(r"\\?\")).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.parent().unwrap(), &link).unwrap();
    let unsafe_path = resolve_audio_backing(&f.root, guid).unwrap_err();
    assert!(matches!(unsafe_path, AssetError::CorruptCooked(message) if message.contains("unsafe audio file component")));
    assert_eq!(fs::read(outside).unwrap(), b"untrusted backing");
    #[cfg(windows)]
    fs::remove_dir(link).unwrap();
}

#[test]
fn cancellable_audio_inspection_stops_between_packets_and_before_sidecar_publication() {
    let fixture = Fixture::new();
    let path = fixture.source("cancel.ogg", OGG);
    let cancelled = AtomicBool::new(false);
    let mut callbacks = 0;
    let result = visit_audio_samples_cancellable(&path, OGG.len() as u64, 8 << 20, &cancelled, |_, _, _| {
        callbacks += 1;
        cancelled.store(true, Ordering::Relaxed);
    });
    assert_eq!(callbacks, 1);
    assert!(result.unwrap_err().to_string().contains("cancelled"));
    assert!(import_audio_cancellable(&fixture.cache, &path, "assets/cancel.ogg", &cancelled, || Ok(())).is_err());
    assert!(!AssetMeta::sidecar_path(&path).exists());
    assert!(fs::read_dir(fixture.cache.root()).unwrap().next().is_none());
}

#[test]
fn changed_source_at_publication_does_not_create_a_sidecar_or_locator() {
    let fixture = Fixture::new();
    let path = fixture.source("revision.wav", &wave(1, 16, 1, 48_000, &[0; 8], &[]));
    let result = import_audio_cancellable(&fixture.cache, &path, "assets/revision.wav", &AtomicBool::new(false), || {
        Err(io::Error::other("source replaced"))
    });
    assert!(result.unwrap_err().to_string().contains("source replaced"));
    assert!(!AssetMeta::sidecar_path(&path).exists());
    assert!(!fixture.cache.root().join("audio-index").exists());
}

#[test]
fn concurrent_first_sidecar_creation_is_loaded_instead_of_replaced() {
    let fixture = Fixture::new();
    let path = fixture.source("first.wav", &wave(1, 16, 1, 48_000, &[0; 8], &[]));
    let mut external = AssetMeta::for_path("assets/first.wav", ImporterKind::Audio);
    external.guid = me_base::AssetGuid::from_hash(b"external first audio");
    external.audio.force_to_mono = true;
    let expected = external.clone();
    let (saved, cook) = import_audio_cancellable(&fixture.cache, &path, "assets/first.wav", &AtomicBool::new(false), || {
        expected.write(&path).map_err(io::Error::other)
    }).unwrap();
    assert_eq!(saved.guid, external.guid);
    assert_eq!(saved.audio, external.audio);
    assert_eq!(cook.header.guid, external.guid);
    let disk_meta = AssetMeta::read(&path, "assets/first.wav", ImporterKind::Audio).unwrap();
    assert_eq!(disk_meta.guid, external.guid);
    assert_eq!(disk_meta.audio, external.audio);
    assert!(resolve_audio_backing(&fixture.root, external.guid).is_ok());
}
