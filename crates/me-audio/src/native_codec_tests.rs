use super::*;
use me_asset::{AssetMeta, CookCache, ImporterKind, cook_audio};

#[test]
fn native_audio_codecs_render_each_load_mode_and_seek() {
    let Some(directory) = std::env::var_os("ME_AUDIO_CODEC_FIXTURES").map(PathBuf::from) else { return; };
    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(sandbox.path().join("cache"), 1 << 24).unwrap();
    for name in ["signal.mp3", "signal.flac", "signal.aac"] {
        let source = directory.join(name);
        let mut meta = AssetMeta::for_path(&format!("assets/{name}"), ImporterKind::Audio);
        for load in [AudioLoadType::DecompressOnLoad, AudioLoadType::CompressedInMemory, AudioLoadType::Streaming] {
            meta.audio.load_type = load;
            let clip = cook_audio(&cache, &source, &meta).unwrap_or_else(|error| panic!("{name} {load:?}: {error}"));
            let mut engine = AudioEngine::new_headless();
            engine.register_file_clip(AudioFileClip::new(clip.header, &clip.path, clip.payload_offset)).unwrap();
            let audio = AudioClipRef::Asset { guid: meta.guid, path: name.into() };
            let id = engine.play_ref(&audio, VoiceParams::default()).unwrap();
            engine.seek_voice_seconds(id, 0.2).unwrap();
            let pcm = render(&mut engine, 1200);
            let channels = pcm.chunks_exact(2).fold([0.0_f32; 2], |peak, samples| {
                [peak[0].max(samples[0].abs()), peak[1].max(samples[1].abs())]
            });
            assert!(channels[0] > 0.035 && channels[1] < 0.02, "{name} {load:?}: {channels:?}");
            assert!((engine.voice_position_seconds(id).unwrap() - 0.225).abs() < 1e-6, "{name} {load:?}");
            assert_eq!(engine.voice_telemetry(id).unwrap().underrun_count, 0, "{name} {load:?}");
        }
    }
}
