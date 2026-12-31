use super::*;

// One 16-frame stereo FLAC block at 48 kHz. The left channel is constant 4096/32768 and the right is silent.
const TINY_FLAC: &[u8] = &[
    b'f', b'L', b'a', b'C', 0x80, 0, 0, 34,
    0, 16, 0, 16, 0, 0, 0, 0, 0, 0,
    0x0b, 0xb8, 0x02, 0xf0, 0x00, 0x00, 0x00, 0x10,
    0xe3, 0x25, 0x3c, 0xd6, 0x67, 0xb4, 0x4f, 0x9a, 0xb2, 0x4b, 0x69, 0x83, 0x29, 0xd3, 0xcf, 0x97,
    0xff, 0xf8, 0x60, 0x18, 0x00, 0x0f, 0x34, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x38, 0xa5,
];

#[test]
fn native_audio_codecs_cook_embedded_flac_and_reject_corrupt_sources() {
    let fixture = Fixture::new();
    let path = fixture.source("valid.FLAC", TINY_FLAC);
    let probe = probe_audio_file(&path).unwrap();
    assert_eq!((probe.source_format, probe.source_channels, probe.sample_rate_hz, probe.total_frames, probe.linear_peak),
        (AudioSourceFormat::Flac, 2, 48_000, 16, 0.125));
    let (meta, clip) = import_audio(&fixture.cache, &path, "assets/valid.FLAC").unwrap();
    assert_eq!(clip.header.source_format, AudioSourceFormat::Flac);
    assert_eq!(float_pcm(&clip), [0.125, 0.0].repeat(16));
    assert_eq!(AudioAssetIndex::scan(&fixture.root).unwrap().resolve(meta.guid, "assets/valid.FLAC").unwrap().path, path);
    for name in ["valid.MP3", "valid.FLAC", "valid.AAC"] {
        assert_eq!(crate::meta::expected_importer(Path::new(name)), Some(ImporterKind::Audio));
    }

    let fixture = Fixture::new();
    invalid(&fixture, "broken.mp3", b"ID3!", |error| matches!(error, AudioImportError::TruncatedData { .. }));
    invalid(&fixture, "wrong.aac", TINY_FLAC, |error| matches!(error, AudioImportError::ContainerExtensionMismatch { .. }));
    invalid(&fixture, "non-lc.aac", &[0xff, 0xf1, 0, 0x80], |error| {
        matches!(error, AudioImportError::DecodeFailed { reason } if reason.contains("AAC-LC"))
    });
    invalid(&fixture, "incomplete.flac", &TINY_FLAC[..TINY_FLAC.len() - 2], |error| {
        matches!(error, AudioImportError::DecodeFailed { .. } | AudioImportError::TruncatedData { .. } | AudioImportError::EmptyAudio)
    });
}

#[test]
fn native_audio_codecs_external_samples_cover_all_residency_modes() {
    let Some(directory) = std::env::var_os("ME_AUDIO_CODEC_FIXTURES").map(PathBuf::from) else { return; };
    let fixture = Fixture::new();
    for (name, format) in [("signal.mp3", AudioSourceFormat::Mp3), ("signal.flac", AudioSourceFormat::Flac), ("signal.aac", AudioSourceFormat::AacAdtsLc)] {
        let input = fs::read(directory.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let path = fixture.source(name, &input);
        if format == AudioSourceFormat::AacAdtsLc {
            let invalid_aac = Fixture::new();
            let mut partial = input.clone();
            partial.extend_from_slice(&[0xff, 0xf1, 0x4c]);
            invalid(&invalid_aac, "partial-tail.aac", &partial, |error| matches!(error, AudioImportError::TruncatedData { .. }));
        }
        let relative = format!("assets/{name}");
        let probe = probe_audio_file(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((probe.source_format, probe.source_channels, probe.sample_rate_hz), (format, 2, 48_000), "{name}");
        assert!((23_000..=26_000).contains(&probe.total_frames), "{name}: {probe:?}");
        let mut seen = 0u64;
        let mut peaks = [0.0_f32; 2];
        visit_audio_samples(&path, 1 << 20, 1 << 16, |channels, total_frames, samples| {
            assert_eq!((channels, total_frames), (2, probe.total_frames));
            for frame in samples.chunks_exact(2) {
                for ch in 0..2 { peaks[ch] = peaks[ch].max(frame[ch].abs()); }
                seen += 1;
            }
        }).unwrap();
        assert_eq!(seen, probe.total_frames, "{name}");
        assert!(peaks[0] > 0.035 && peaks[1] < 0.02, "{name}: {peaks:?}");

        let (mut meta, _) = import_audio(&fixture.cache, &path, &relative).unwrap();
        let sidecar = AssetMeta::sidecar_path(&path);
        let original = fs::read(&sidecar).unwrap();
        for load in [AudioLoadType::DecompressOnLoad, AudioLoadType::CompressedInMemory, AudioLoadType::Streaming] {
            meta.audio.load_type = load;
            let clip = cook_audio(&fixture.cache, &path, &meta).unwrap();
            assert_eq!(load_cooked_audio_header(&clip.path).unwrap(), clip);
            let portable = cook_audio_portable(&fixture.cache, &path, &meta).unwrap();
            assert_eq!(read_portable_audio_header(&mut File::open(&portable.path).unwrap(), fs::metadata(&portable.path).unwrap().len()).unwrap().0, portable.header);
            assert_eq!((clip.header.guid, clip.header.source_format, clip.header.total_frames), (meta.guid, format, probe.total_frames));
            if load != AudioLoadType::DecompressOnLoad {
                assert_eq!(clip.header.seek_table.len() as u64, probe.total_frames.div_ceil(AUDIO_SEEK_CHUNK_FRAMES as u64));
            }
        }
        assert_eq!(fs::read(sidecar).unwrap(), original, "{name}");
    }
}
