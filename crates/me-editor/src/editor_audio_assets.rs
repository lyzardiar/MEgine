//! Project audio identity and cooked backing for the production Editor host.

use super::Runtime;
use super::super::{AssetInfo, ClipInfo, ImportError, ImportSettings, LoadType};
use me_app::App;
use me_ecs::World;
use me_asset::{AssetLease, AssetMeta, LoadedAsset, ReadyAssetServer, SharedAudioClip, AudioAssetIndex, AudioImportSettings, AudioLoadType, AudioSourceFormat, CookCache, CookedAudioClip, ImporterKind};
use me_audio::{AudioEngine, AudioFileClip};
use super::super::{inspection::Revision, picker::Catalog};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use me_base::AssetGuid;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, rc::Rc, time::SystemTime};

#[derive(Default)]
pub(super) struct Index {
    root: Option<PathBuf>,
    revision: Option<u64>,
    catalog: Rc<Catalog>,
    empty_catalog: Rc<Catalog>,
    sources: Option<AudioAssetIndex>,
    audition: Option<(PathBuf, PathBuf, AssetGuid, PathBuf)>,
    mounted_root: PathBuf,
    registered: HashMap<AssetGuid, (SystemTime, AssetLease)>,
    server: ReadyAssetServer,
}

pub(crate) fn install_index(app: &mut App, root: &Path, entries: Vec<(PathBuf, AssetGuid)>, sources: Option<AudioAssetIndex>) -> bool {
    let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() else { return false };
    runtime.assets.catalog = Rc::new(Catalog::new(root, entries));
    runtime.assets.sources = sources;
    runtime.assets.root = Some(root.to_owned());
    runtime.assets.revision = None;
    true
}

pub(super) fn refresh(app: &mut App, root: &Path) {
    if let Some(hint) = app.world.get_resource::<crate::scene_ops::PlayAudioRefreshHint>().copied() {
        if !hint.has_audio_or_scripts {
            return;
        }
        let cached = app.world.get_non_send::<Runtime>().is_some_and(|runtime| {
            runtime.assets.root.as_deref() == Some(root) && runtime.assets.revision == Some(hint.revision)
        });
        if cached {
            return;
        }
        refresh_index_inner(&mut app.world, root, true);
        if let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() {
            runtime.assets.revision = Some(hint.revision);
        }
        return;
    }
    refresh_index(&mut app.world, root);
}

fn refresh_index(world: &mut World, root: &Path) {
    refresh_index_inner(world, root, false);
}

fn refresh_index_inner(world: &mut World, root: &Path, skip_empty_sources: bool) {
    if let Some(mut runtime) = world.get_non_send_mut::<Runtime>() {
        let snapshot = me_asset::ProjectFileSnapshot::scan(root).ok();
        let entries: Vec<(PathBuf, AssetGuid)> = match &snapshot {
            Some(snapshot) => snapshot.files().iter()
                .filter(|(_, path)| super::super::is_audio(path))
                .filter_map(|(_, path)| Some((path.clone(), sidecar(root, path).ok()?.guid)))
                .collect(),
            None => scan_audio_best_effort(root),
        };
        let sources = if skip_empty_sources && entries.is_empty() {
            None
        } else {
            snapshot.as_ref().and_then(|snapshot| AudioAssetIndex::from_snapshot(snapshot).ok())
                .or_else(|| AudioAssetIndex::scan(root).ok())
        };
        runtime.assets.catalog = Rc::new(Catalog::new(root, entries));
        runtime.assets.sources = sources;
        runtime.assets.root = Some(root.to_owned());
        runtime.assets.revision = None;
    }
}

fn scan_audio_best_effort(root: &Path) -> Vec<(PathBuf, AssetGuid)> {
    let mount = me_project::asset_mount(root);
    let mut stack = vec![mount];
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(dir) else { continue };
        for entry in read.flatten() {
            if !me_project::asset_entry_visible(&entry) { continue; }
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() { stack.push(path); }
            else if kind.is_file() && super::super::is_audio(&path) && let Ok(meta) = sidecar(root, &path) {
                out.push((path, meta.guid));
            }
        }
    }
    out
}

pub(crate) fn index_ready(app: &App, root: &Path) -> Option<bool> {
    Some(app.world.get_non_send::<Runtime>()?.assets.root.as_deref() == Some(root))
}

pub(super) fn catalog(app: &App, root: &Path) -> Option<Rc<Catalog>> {
    let runtime = app.world.get_non_send::<Runtime>()?;
    Some(Rc::clone(if runtime.assets.root.as_deref() == Some(root) { &runtime.assets.catalog } else { &runtime.assets.empty_catalog }))
}

pub(super) fn entries(app: &App, root: &Path) -> Vec<(PathBuf, AssetGuid)> {
    catalog(app, root).map_or_else(Vec::new, |catalog| catalog.entries().iter()
        .map(|entry| (entry.path.to_path_buf(), entry.guid)).collect())
}

pub(super) fn resolve(app: &App, root: &Path, guid: AssetGuid) -> Option<PathBuf> {
    let catalog = catalog(app, root)?;
    resolve_catalog(&catalog, root, guid)
}

fn resolve_catalog(catalog: &Catalog, root: &Path, guid: AssetGuid) -> Option<PathBuf> {
    let mut matches = catalog.candidates(guid).filter(|path| path.is_file());
    let path = matches.next()?;
    if matches.next().is_some() || sidecar(root, path).ok()?.guid != guid { return None; }
    Some(path.to_owned())
}

pub(super) fn canonicalize_paths(app: &App, scene: &mut me_scene::SceneAsset) {
    if let Some(index) = app.world.get_non_send::<Runtime>().and_then(|runtime| runtime.assets.sources.as_ref()) {
        scene.refresh_audio_clip_paths(index);
    }
}

fn relative(root: &Path, path: &Path) -> Result<String, String> {
    let relative = path.strip_prefix(root).map_err(|_| "Audio source is outside the project")?;
    Ok(relative.to_string_lossy().replace('\\', "/"))
}

fn sidecar(root: &Path, path: &Path) -> Result<AssetMeta, String> {
    let relative = relative(root, path)?;
    if !path.is_file() || !AssetMeta::sidecar_path(path).is_file() { return Err("Audio source or sidecar is missing".into()); }
    let meta = AssetMeta::read(path, &relative, ImporterKind::Audio).map_err(|error| error.to_string())?;
    if meta.guid.is_zero() || !matches!(meta.importer, ImporterKind::Audio | ImporterKind::Raw) { return Err("Invalid audio sidecar".into()); }
    Ok(meta)
}

fn publish_audio_settings(path: &Path, meta: &AssetMeta, expected: &Revision) -> Result<(), std::io::Error> {
    let sidecar = AssetMeta::sidecar_path(path);
    let parent = sidecar.parent().ok_or_else(|| std::io::Error::other("Missing audio sidecar directory"))?;
    me_project::atomic_ron_checked(&sidecar, parent, meta, true, || {
        let current = Revision::read(path);
        if expected.has_regular_sidecar() && current.has_regular_sidecar() && current == *expected { Ok(()) }
        else { Err(me_project::ProjectError::at("RevisionConflict", &sidecar, "Audio source or sidecar changed during import")) }
    }).map(|_| ()).map_err(std::io::Error::other)
}

fn restore_audio_backing(app: &mut App, root: &Path, path: &Path, relative: &str, previous_guid: AssetGuid) -> bool {
    if me_asset::invalidate_audio_backing(root, previous_guid).is_err() {
        forget(&mut app.world, previous_guid);
        refresh(app, root);
        return false;
    }
    let restored = if sidecar(root, path).is_ok() {
        let expected = Revision::read(path);
        match CookCache::new(root.join("Library/Cache"), 2 << 30) {
            Ok(cache) => me_asset::cooker::audio::import_audio_cancellable(&cache, path, relative, &AtomicBool::new(false), || {
                if Revision::read(path) == expected { Ok(()) }
                else { Err(std::io::Error::other("Audio source or sidecar changed during cache recovery")) }
            }).is_ok(),
            Err(_) => false,
        }
    } else { false };
    forget(&mut app.world, previous_guid);
    refresh(app, root);
    restored
}

fn settings(value: ImportSettings) -> AudioImportSettings {
    AudioImportSettings {
        load_type: match value.load_type {
            LoadType::DecompressOnLoad => AudioLoadType::DecompressOnLoad,
            LoadType::CompressedInMemory => AudioLoadType::CompressedInMemory,
            LoadType::Streaming => AudioLoadType::Streaming,
        },
        force_to_mono: value.force_to_mono, preload_audio_data: value.preload,
    }
}

type Peaks = Result<[f32; 64], String>;

fn cached_peaks(path: &Path) -> Option<[f32; 64]> {
    use std::io::Read;
    let mut file = me_project::open_plain_file(path, false, false).ok()?;
    let mut bytes = [0; 64 * 4];
    if file.metadata().ok()?.len() != bytes.len() as u64 { return None; }
    file.read_exact(&mut bytes).ok()?;
    let peaks = std::array::from_fn(|i| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    peaks.iter().all(|peak| (0.0..=1.0).contains(peak)).then_some(peaks)
}

fn read_peaks(cook: &CookedAudioClip) -> Peaks {
    cached_peaks(&cook.path.with_extension("audio-peaks-v2"))
        .ok_or_else(|| "Waveform is not cached.".into())
}

fn build_peaks(source: &Path, mono: bool, cancelled: &AtomicBool) -> Peaks {
    let mut peaks = [0.0f32; 64];
    let mut cursor = 0;
    me_asset::cooker::audio::visit_audio_samples_cancellable(source, 512 << 20, 192_000_000, cancelled, |channels, frames, samples| {
        for frame in samples.chunks_exact(usize::from(channels)) {
            let bucket = (cursor * 64 / frames) as usize;
            let value = if mono { (0.5 * (frame[0] + frame[frame.len() - 1])).abs() }
                else { frame.iter().map(|sample| sample.abs()).fold(0.0f32, f32::max) };
            peaks[bucket] = peaks[bucket].max(value);
            cursor += 1;
        }
    }).map_err(|err| format!("Waveform unavailable: {err}"))?;
    let peak = peaks.iter().copied().fold(0.0f32, f32::max);
    if peak > 0.0 { for value in &mut peaks { *value = (*value / peak).clamp(0.0, 1.0); } }
    Ok(peaks)
}

fn ensure_peaks(source: &Path, cook: &CookedAudioClip, revision: &Revision, cancelled: &AtomicBool) -> Peaks {
    if let Ok(peaks) = read_peaks(cook) { return Ok(peaks); }
    if cancelled.load(Ordering::Relaxed) { return Err("Audio selection changed".into()); }
    let peaks = build_peaks(source, cook.header.force_to_mono, cancelled)?;
    if cancelled.load(Ordering::Relaxed) || !revision.compatible_import(&Revision::read(source)) {
        return Err("Audio source changed while reading its waveform".into());
    }
    let mut bytes = [0; 64 * 4];
    for (bytes, peak) in bytes.chunks_exact_mut(4).zip(peaks) { bytes.copy_from_slice(&peak.to_le_bytes()); }
    if let Err(error) = crate::scene_document::atomic_write(&cook.path.with_extension("audio-peaks-v2"), &bytes) {
        tracing::warn!(path = %cook.path.display(), %error, "failed to cache audio waveform");
    }
    Ok(peaks)
}

fn summary(meta: AssetMeta, cook: &CookedAudioClip, peaks: Peaks) -> AssetInfo {
    let header = &cook.header;
    let codec = match header.source_format {
        AudioSourceFormat::WavPcmU8 => "WAV PCM 8-bit", AudioSourceFormat::WavPcmS16Le => "WAV PCM 16-bit",
        AudioSourceFormat::WavPcmS24Le => "WAV PCM 24-bit", AudioSourceFormat::WavFloatF32Le => "WAV Float 32-bit",
        AudioSourceFormat::OggVorbisI => "OGG Vorbis I", AudioSourceFormat::Mp3 => "MP3",
        AudioSourceFormat::Flac => "FLAC", AudioSourceFormat::AacAdtsLc => "AAC-LC (ADTS)",
    };
    AssetInfo {
        backing: cook.path.clone(), guid: meta.guid,
        settings: ImportSettings {
            load_type: match meta.audio.load_type {
                AudioLoadType::DecompressOnLoad => LoadType::DecompressOnLoad,
                AudioLoadType::CompressedInMemory => LoadType::CompressedInMemory,
                AudioLoadType::Streaming => LoadType::Streaming,
            },
            force_to_mono: meta.audio.force_to_mono, preload: meta.audio.preload_audio_data,
        },
        clip: ClipInfo {
            codec: codec.into(), source_channels: header.source_channels, channels: header.effective_channels, sample_rate: header.sample_rate_hz,
            frames: header.total_frames, peak_dbfs: header.peak_dbfs, payload_bytes: header.payload_byte_len,
            waveform_warning: peaks.as_ref().err().cloned(), peaks: peaks.unwrap_or([0.0; 64]),
        },
    }
}

fn matches_settings(cook: &CookedAudioClip, settings: AudioImportSettings) -> bool {
    let header = &cook.header;
    header.load_type == settings.load_type && header.force_to_mono == settings.force_to_mono && header.preload_audio_data == settings.preload_audio_data
}

fn error(message: impl ToString, retained_cook: bool) -> ImportError { ImportError { message: message.to_string(), retained_cook } }

fn lookup(root: &Path, path: &Path) -> Result<(AssetMeta, CookedAudioClip), ImportError> {
    let meta = sidecar(root, path).map_err(|message| error(message, false))?;
    let cook = me_asset::resolve_audio_backing(root, meta.guid).map_err(|message| error(message, false))?;
    if !matches_settings(&cook, meta.audio) { return Err(error("Cook settings differ from the audio sidecar. Reimport the asset.", true)); }
    Ok((meta, cook))
}

pub(super) fn info(_app: &App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
    let (meta, cook) = lookup(root, path)?;
    Ok(summary(meta, &cook, read_peaks(&cook)))
}

/// The interactive Inspector never trusts a locator alone. The importer keys cooks by the
/// source bytes, GUID and settings, including when a file was replaced at the same path.
pub(super) fn read_preview(root: &Path, path: &Path, playing: bool, cancelled: &AtomicBool) -> Result<AssetInfo, ImportError> {
    let relative = relative(root, path).map_err(|message| error(message, false))?;
    let root = root.canonicalize().map_err(|message| error(message, false))?;
    let source = me_project::contained_file(&root, Path::new(&relative), "AudioSourceMissing").map_err(|message| error(message, false))?;
    let sidecar_path = AssetMeta::sidecar_path(&source);
    match fs::symlink_metadata(&sidecar_path) {
        Ok(_) => {
            let file = me_project::open_plain_file(&sidecar_path, false, false).map_err(|err| error(err, false))?;
            if file.metadata().map_err(|err| error(err, false))?.len() > 1 << 20 { return Err(error("Audio sidecar exceeds 1 MiB", false)); }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(error(err, false)),
    }
    if playing {
        let (meta, cook) = lookup(&root, &source)?;
        return Ok(summary(meta, &cook, read_peaks(&cook)));
    }
    let revision = Revision::read(&source);
    if cancelled.load(Ordering::Relaxed) { return Err(error("Audio selection changed", false)); }
    let retained = sidecar(&root, &source).ok().is_some_and(|meta| me_asset::resolve_audio_backing(&root, meta.guid).is_ok());
    let cache = CookCache::new(root.join("Library/Cache"), 2 << 30).map_err(|message| error(message, retained))?;
    let validate = || {
        if revision.compatible_import(&Revision::read(&source)) { Ok(()) }
        else { Err(std::io::Error::other("Audio source or sidecar changed during import")) }
    };
    let (meta, cook) = me_asset::cooker::audio::import_audio_cancellable(&cache, &source, &relative, cancelled, validate)
        .map_err(|message| error(message, retained))?;
    let peaks = ensure_peaks(&source, &cook, &revision, cancelled);
    Ok(summary(meta, &cook, peaks))
}

pub(crate) fn index_source(app: &mut App, root: &Path, path: &Path) {
    let Ok(meta) = sidecar(root, path) else { return; };
    update_source(app, root, path, meta.guid, meta.audio);
}

fn update_source(app: &mut App, root: &Path, path: &Path, guid: AssetGuid, settings: AudioImportSettings) {
    let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() else { return; };
    if runtime.assets.root.as_deref() != Some(root) { return; }
    Catalog::publish(&mut runtime.assets.catalog, root, path, guid);
    if let Some(index) = &mut runtime.assets.sources && let Ok(relative) = relative(root, path) {
        index.update_source(me_asset::AudioAssetSource { guid, relative, path: path.to_owned(), settings });
    }
}

pub(super) fn accept_inspection(app: &mut App, root: &Path, path: &Path, asset: &AssetInfo) {
    if let Some(mut runtime) = app.world.get_non_send_mut::<Runtime>() {
        runtime.assets.audition = Some((root.to_owned(), path.to_owned(), asset.guid, asset.backing.clone()));
    }
    update_source(app, root, path, asset.guid, settings(asset.settings));
}

pub(super) fn bind_source(app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
    let info = read_preview(root, path, false, &AtomicBool::new(false))?;
    if index_ready(app, root) == Some(false) { refresh(app, root); }
    else { update_source(app, root, path, info.guid, settings(info.settings)); }
    Ok(info)
}

pub(super) fn inspect(app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
    let info = read_preview(root, path, false, &AtomicBool::new(false))?;
    accept_inspection(app, root, path, &info);
    Ok(info)
}

pub(super) fn import(app: &mut App, root: &Path, path: &Path, value: Option<ImportSettings>, expected: Option<&Revision>) -> Result<AssetInfo, ImportError> {
    let relative = relative(root, path).map_err(|message| error(message, false))?;
    let canonical_root = root.canonicalize().map_err(|message| error(message, false))?;
    let path = me_project::contained_file(&canonical_root, Path::new(&relative), "AudioSourceMissing").map_err(|message| error(message, false))?;
    let before_meta_read = Revision::read(&path);
    if expected.is_some_and(|revision| revision != &before_meta_read) {
        return Err(error("Audio source or sidecar changed before import. Keep this draft or revert to load the current file.", false));
    }
    if value.is_some() && !before_meta_read.has_regular_sidecar() {
        return Err(error("Audio sidecar is missing, invalid, or not a regular file. Keep this draft and repair the sidecar before applying.", false));
    }
    let existing = match sidecar(&canonical_root, &path) {
        Ok(meta) => Some(meta),
        Err(_) if value.is_none() => None,
        Err(message) => return Err(error(format!("Audio sidecar is unavailable or invalid: {message}"), false)),
    };
    let previous = existing.as_ref().and_then(|meta| me_asset::resolve_audio_backing(root, meta.guid).ok());
    let cache = CookCache::new(root.join("Library/Cache"), 2 << 30).map_err(|message| error(message, previous.is_some()))?;
    let (meta, cook) = if let Some(value) = value {
        let original = existing.ok_or_else(|| error("Audio sidecar is missing", previous.is_some()))?;
        if Revision::read(&path) != before_meta_read {
            return Err(error("Audio source or sidecar changed before Apply. Keep this draft and reload the current file.", previous.is_some()));
        }
        let mut meta = original.clone();
        meta.audio = settings(value);
        let cook = me_asset::cook_audio(&cache, &path, &meta).map_err(|message| error(message, previous.is_some()))?;
        if let Err(write_error) = publish_audio_settings(&path, &meta, &before_meta_read) {
            let restored = restore_audio_backing(app, root, &path, &relative, meta.guid);
            let message = if restored { write_error.to_string() }
                else { format!("{write_error}. The current audio backing could not be restored; reimport the clip before playback.") };
            return Err(error(message, restored));
        }
        (meta, cook)
    } else {
        me_asset::import_audio(&cache, &path, &relative).map_err(|message| error(message, previous.is_some()))?
    };
    forget(&mut app.world, meta.guid);
    refresh(app, root);
    let headless = app.world.get_non_send::<Runtime>().is_some_and(|runtime| runtime.headless);
    let peaks = if headless { ensure_peaks(&path, &cook, &Revision::read(&path), &AtomicBool::new(false)) } else { read_peaks(&cook) };
    Ok(summary(meta, &cook, peaks))
}

pub(crate) fn residency_stats(app: &App) -> Option<me_asset::AssetServerStats> {
    app.world.get_non_send::<Runtime>().map(|runtime| runtime.assets.server.stats())
}

pub(super) fn retain_clips(world: &mut World, sorted_guids: &[AssetGuid]) {
    let Some(mut runtime) = world.get_non_send_mut::<Runtime>() else { return; };
    let assets = &mut runtime.assets;
    let removed: Vec<_> = assets.registered.extract_if(|guid, _| sorted_guids.binary_search(guid).is_err()).map(|(guid, _)| guid).collect();
    if removed.is_empty() { return; }
    assets.server.collect_unused();
    if let Some(mut audio) = world.get_non_send_mut::<AudioEngine>() {
        for guid in removed { audio.unregister_file_clip(guid); }
    }
}

fn forget(world: &mut World, guid: AssetGuid) {
    if let Some(mut runtime) = world.get_non_send_mut::<Runtime>() && runtime.assets.registered.remove(&guid).is_some() {
        runtime.assets.server.collect_unused();
    }
    if let Some(mut audio) = world.get_non_send_mut::<AudioEngine>() { audio.unregister_file_clip(guid); }
}

pub(super) fn register(world: &mut World, root: &Path, guid: AssetGuid) -> Result<(), String> {
    if world.get_non_send::<Runtime>().is_none_or(|runtime| runtime.assets.root.as_deref() != Some(root)) { refresh_index(world, root); }
    let find_source = |world: &World| {
        let runtime = world.get_non_send::<Runtime>()?;
        if let Some(index) = &runtime.assets.sources { return index.resolve(guid, "").ok().cloned(); }
        let path = resolve_catalog(&runtime.assets.catalog, root, guid)?;
        let meta = sidecar(root, &path).ok()?;
        Some(me_asset::AudioAssetSource { guid, relative: relative(root, &path).ok()?, path, settings: meta.audio })
    };
    let source = find_source(world).or_else(|| { refresh_index(world, root); find_source(world) });
    let Some(source) = source else {
        forget(world, guid);
        return Err(format!("Missing Audio ({guid})"));
    };
    let cook = match me_asset::resolve_audio_backing(root, guid) {
        Ok(cook) if matches_settings(&cook, source.settings) => cook,
        _ => {
            let cache = CookCache::new(root.join("Library/Cache"), 2 << 30).map_err(|error| error.to_string())?;
            me_asset::import_audio(&cache, &source.path, &source.relative).map_err(|error| error.to_string())?.1
        }
    };
    register_cook(world, root, cook)
}

pub(super) fn audition(app: &mut App, root: &Path, path: &Path) -> Result<AssetGuid, String> {
    if app.world.get_non_send::<Runtime>().is_some_and(|runtime| runtime.headless) {
        let guid = info(app, root, path).map_err(|err| err.message)?.guid;
        register(&mut app.world, root, guid)?;
        return Ok(guid);
    }
    let runtime = app.world.get_non_send::<Runtime>().ok_or("Audio engine unavailable")?;
    let (_, _, guid, backing) = runtime.assets.audition.as_ref().filter(|(project, source, _, _)| project == root && source == path)
        .ok_or("Audio preview is not ready")?;
    let guid = *guid;
    if runtime.assets.root.as_deref() == Some(root) && runtime.assets.catalog.candidates(guid).any(|entry| entry != path) {
        return Err(format!("Duplicate audio GUID {guid}"));
    }
    let cook = me_asset::load_cooked_audio_header(backing).map_err(|err| format!("Audio preview cache unavailable. Reimport this clip: {err}"))?;
    if cook.header.guid != guid { return Err("Audio preview backing changed. Reimport this clip.".into()); }
    register_cook(&mut app.world, root, cook)?;
    Ok(guid)
}

fn register_cook(world: &mut World, root: &Path, cook: CookedAudioClip) -> Result<(), String> {
    let guid = cook.header.guid;
    let modified = fs::metadata(&cook.path).and_then(|metadata| metadata.modified()).map_err(|error| error.to_string())?;
    let assets = &world.get_non_send::<Runtime>().ok_or("Audio Engine unavailable")?.assets;
    if assets.mounted_root != root {
        retain_clips(world, &[]);
        world.non_send_mut::<Runtime>().assets.mounted_root = root.to_owned();
    } else if let Some((stamp, lease)) = assets.registered.get(&guid) && *stamp == modified
        && let Some(LoadedAsset::SharedAudio(current)) = assets.server.get(lease.handle()).and_then(|slot| slot.payload.as_ref())
        && current.path == cook.path && *current.header == cook.header && current.payload_offset == cook.payload_offset {
        return Ok(());
    }
    let clip = Arc::new(SharedAudioClip { header: Arc::new(cook.header), path: cook.path, payload_offset: cook.payload_offset });
    world.get_non_send_mut::<AudioEngine>().ok_or("Audio Engine unavailable")?
        .register_file_clip(AudioFileClip::new(Arc::clone(&clip.header), clip.path.clone(), clip.payload_offset)).map_err(|error| error.to_string())?;
    let assets = &mut world.non_send_mut::<Runtime>().assets;
    let lease = assets.server.lease_audio_ready(root, clip);
    assets.registered.insert(guid, (modified, lease));
    drop(assets.server.take_events());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> (me_project::StagingDir, PathBuf, AssetMeta) {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let path = temp.path().join("assets/clip.wav");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"source").unwrap();
        let meta = AssetMeta::for_path("assets/clip.wav", ImporterKind::Audio);
        meta.write(&path).unwrap();
        (temp, path, meta)
    }

    #[test]
    fn audio_settings_publish_preserves_external_guid_and_sidecar_edits() {
        let (_temp, path, original) = fixture();
        let expected = Revision::read(&path);
        let mut external = original.clone();
        external.guid = AssetGuid::from_hash(b"external audio identity");
        external.audio.force_to_mono = true;
        external.write(&path).unwrap();
        let external_bytes = fs::read(AssetMeta::sidecar_path(&path)).unwrap();

        let mut draft = original;
        draft.audio.load_type = AudioLoadType::Streaming;
        let error = publish_audio_settings(&path, &draft, &expected).unwrap_err();
        assert!(error.to_string().contains("RevisionConflict"));
        assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), external_bytes);
        assert_eq!(AssetMeta::read(&path, "assets/clip.wav", ImporterKind::Audio).unwrap().guid, external.guid);
    }

    #[test]
    fn audio_settings_publish_rejects_deleted_and_malformed_sidecars_without_recreating_them() {
        let (_temp, path, original) = fixture();
        let deleted_revision = Revision::read(&path);
        fs::remove_file(AssetMeta::sidecar_path(&path)).unwrap();
        let mut draft = original.clone();
        draft.audio.force_to_mono = true;
        assert!(publish_audio_settings(&path, &draft, &deleted_revision).is_err());
        assert!(!AssetMeta::sidecar_path(&path).exists());

        original.write(&path).unwrap();
        let malformed_revision = Revision::read(&path);
        fs::write(AssetMeta::sidecar_path(&path), b"not a valid sidecar").unwrap();
        let malformed = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
        assert!(publish_audio_settings(&path, &draft, &malformed_revision).is_err());
        assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), malformed);
    }

    #[test]
    fn audio_settings_publish_accepts_unchanged_sidecar_and_keeps_guid() {
        let (_temp, path, original) = fixture();
        let expected = Revision::read(&path);
        let mut draft = original.clone();
        draft.audio.load_type = AudioLoadType::Streaming;
        publish_audio_settings(&path, &draft, &expected).unwrap();
        let saved = AssetMeta::read(&path, "assets/clip.wav", ImporterKind::Audio).unwrap();
        assert_eq!(saved.guid, original.guid);
        assert_eq!(saved.audio, draft.audio);
    }
}
