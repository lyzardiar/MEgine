//! Adapter for the shared disk font index and importer.

use super::{EditorFontBridge, FontBackend, FontChoice, FontIssue, FontRef, FontSnapshot, ImportView, Observation, Specimen};
use crate::compositor::EditorCompositor;
use me_app::App;
use me_asset::{AssetMeta, FontAssetIndex, FontAssetIssue, FontAssetSource, FontImportError, FontImportSettings, FontSummary, ImporterKind};
use me_asset::font_index::FontAssetFiles;
use me_ecs::{Entity, Resource, bevy_ecs};
use me_project::{ProjectFontSettings, ProjectFontSettingsState};
use me_ui::{CanvasFontFaceKey, MissingGlyphDiagnostic};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Read, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::SystemTime};

#[derive(Default)]
struct FontAssets {
    observed: Mutex<Option<ObservedFonts>>,
    invalidated: Mutex<BTreeSet<(PathBuf, String)>>,
}

#[derive(Default)]
struct ObservedFonts {
    project: PathBuf,
    directories: FontAssetFiles,
    index: FontAssetIndex,
    fonts: BTreeMap<String, CachedFont>,
    settings: [Option<FileStamp>; 2],
    dirty: bool,
    pending: bool,
}

struct CachedFont {
    stamps: Option<[Option<FileStamp>; 2]>,
    retry: bool,
    needs_import: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ScanMode { Synchronous, Requested, Background }

#[derive(Eq, PartialEq)]
struct FileStamp(u64, SystemTime, Option<SystemTime>, bool);

#[derive(Resource)]
struct PublishedIndex { index: Arc<FontAssetIndex>, project_stack: Vec<CanvasFontFaceKey> }

pub(crate) fn mount(app: &mut App) { app.world.insert_resource(EditorFontBridge(Arc::new(FontAssets::default()))); }

#[cfg(test)]
pub(crate) fn mount_test_index(app: &mut App, root: &Path) {
    mount(app);
    let index = Arc::new(FontAssetIndex::scan(root).unwrap());
    app.world.insert_resource(PublishedIndex { index, project_stack: Vec::new() });
}

struct Snapshot { index: Arc<FontAssetIndex>, settings: ProjectFontSettings }
impl FontSnapshot for Snapshot {
    fn publish(self: Box<Self>, app: &mut App, compositor: &mut EditorCompositor, _: u64) {
        let project_stack = self.settings.ordered_refs().filter_map(|reference| self.index.resolve(reference).ok())
            .map(|source| CanvasFontFaceKey { guid: source.key.guid, face_index: source.key.face_index }).collect();
        compositor.publish_canvas_fonts(app, self.index.clone(), self.settings);
        app.world.insert_resource(PublishedIndex { index: self.index, project_stack });
    }
}

fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; metadata.file_attributes() & 0x400 != 0 }
    #[cfg(not(windows))]
    { metadata.is_symlink() }
}

fn stamp(path: &Path) -> Option<FileStamp> {
    let metadata = fs::symlink_metadata(path).ok()?;
    Some(FileStamp(metadata.len(), metadata.modified().ok()?, metadata.created().ok(), reparse(&metadata)))
}

fn relative(project: &Path, path: &Path) -> Result<String, FontIssue> {
    path.strip_prefix(project).ok().filter(|path| me_project::relative_path(path).is_ok())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .ok_or_else(|| FontIssue { code: "InvalidPath", message: "Expected a project-relative font".into() })
}

fn contained(project: &Path, path: &str) -> Result<(), FontIssue> {
    project.canonicalize().map_err(|error| FontIssue { code: "InvalidPath", message: error.to_string() })
        .and_then(|root| me_project::contained_file(&root, Path::new(path), "FileMissing").map(|_| ())
            .map_err(|error| FontIssue { code: "InvalidPath", message: error.to_string() }))
}

fn issue(error: FontImportError) -> FontIssue { FontIssue { code: error.code(), message: error.to_string() } }

fn choose(reference: FontRef, summary: &FontSummary) -> FontChoice {
    let restricted = (summary.fs_type & 0x000f) == 0x0002 || (summary.fs_type & 0x0200) != 0;
    let fields = [
        summary.family_name.clone(),
        summary.postscript_name.clone().unwrap_or_else(|| "—".into()),
        format!("{:?} · {}", summary.style, summary.weight),
        match summary.outline_kind {
            me_asset::FontOutlineKind::TrueType => "TrueType (glyf)",
            me_asset::FontOutlineKind::Cff => "OpenType CFF",
            me_asset::FontOutlineKind::Cff2 => "OpenType CFF2",
        }.into(),
        summary.units_per_em.to_string(),
        format!("{} / {} / {}", summary.ascender, summary.descender, summary.line_gap),
        summary.glyph_count.to_string(),
        format!("0x{:04X} · {}", summary.fs_type, if restricted { "Restricted" } else { "Allowed" }),
    ];
    FontChoice { reference, face: summary.face_index, count: summary.num_faces, fields, restricted }
}

fn source_choice(source: &FontAssetSource) -> FontChoice { choose(source.reference(), &source.summary) }

impl FontAssets {
    fn observe_disk(&self, project: &Path, final_read: bool, mode: ScanMode, cancelled: impl Fn() -> bool) -> Observation {
        let mut observed = self.observed.lock().expect("font observer lock intact");
        if cancelled() { return Observation::Unchanged; }
        if !observed.as_ref().is_some_and(|seen| seen.project == project) {
            *observed = Some(ObservedFonts { project: project.to_owned(), dirty: true, ..Default::default() });
        }
        let seen = observed.as_mut().expect("font observer initialized");
        let Ok(files) = seen.directories.discover_cancellable(project, &cancelled) else { return Observation::PendingWrite; };
        for (root, path) in std::mem::take(&mut *self.invalidated.lock().expect("font invalidation lock intact")) {
            if root == project && let Some(cached) = seen.fonts.get_mut(&path) { cached.stamps = None; }
        }
        let settings_path = project.join(me_project::PROJECT_FONT_SETTINGS_REL_PATH);
        let settings_stamps = [stamp(&settings_path), settings_path.parent().and_then(stamp)];
        seen.dirty |= seen.settings != settings_stamps;
        seen.settings = settings_stamps;
        let mut previous = std::mem::take(&mut seen.fonts);
        let mut pending = false;
        let mut needs_import = false;
        for file in files {
            if cancelled() { break; }
            let path = file.relative();
            let sidecar = AssetMeta::sidecar_path(file.path());
            let mut stamps = [stamp(file.path()), stamp(&sidecar)];
            let cached = previous.remove_entry(path);
            if let Some((path, cached)) = cached && cached.stamps.as_ref() == Some(&stamps)
                && !(seen.pending && cached.retry)
                && !(cached.needs_import && mode != ScanMode::Background)
            {
                needs_import |= cached.needs_import;
                seen.fonts.insert(path, cached);
                continue;
            }
            seen.dirty = true;
            let mut issue = seen.index.read_disk_file(&file);
            let missing = file.editor_visible() && issue == Some(FontAssetIssue::SidecarMissing) && stamps[0].is_some();
            let defer_import = missing && mode == ScanMode::Background;
            let retry_import = if missing && !defer_import {
                match file.import_if_missing(project) {
                    Ok(_) => {
                        stamps[1] = stamp(&sidecar);
                        issue = seen.index.read_disk_file(&file);
                        false
                    }
                    Err(FontImportError::CorruptFontData | FontImportError::Io(_)) => true,
                    Err(_) => false,
                }
            } else { false };
            let retry = retry_import || file.editor_visible() && matches!(issue, Some(FontAssetIssue::CorruptFontBinary | FontAssetIssue::SidecarInvalid));
            pending |= retry;
            needs_import |= defer_import;
            seen.fonts.insert(path.to_owned(), CachedFont { stamps: (!cancelled()).then_some(stamps), retry, needs_import: defer_import });
        }
        if cancelled() {
            seen.fonts.append(&mut previous);
            seen.pending |= pending;
            return Observation::Unchanged;
        }
        for path in previous.keys() {
            seen.dirty = true;
            seen.index.remove_path(path);
        }
        seen.pending = pending && !final_read;
        if needs_import { return Observation::NeedsImport; }
        if seen.pending { return Observation::PendingWrite; }
        if !std::mem::take(&mut seen.dirty) && mode != ScanMode::Requested { return Observation::Unchanged; }
        let state = ProjectFontSettings::load_state(project);
        let mut hash = blake3::Hasher::new();
        hash.update(&seen.index.content_hash());
        hash.update(&[u8::from(matches!(&state, ProjectFontSettingsState::Legacy))]);
        let (settings, issue) = state.for_runtime();
        if let Some(issue) = issue { hash.update(issue.to_string().as_bytes()); }
        hash.update(ron::to_string(&settings).expect("font settings serialize").as_bytes());
        Observation::Ready { fingerprint: *hash.finalize().as_bytes(), snapshot: Box::new(Snapshot { index: Arc::new(seen.index.clone()), settings }) }
    }
}

impl FontBackend for FontAssets {
    fn observe(&self, project: &Path, final_read: bool) -> Observation { self.observe_disk(project, final_read, ScanMode::Synchronous, || false) }

    fn observe_requested(&self, project: &Path, final_read: bool) -> Observation { self.observe_disk(project, final_read, ScanMode::Requested, || false) }

    fn observe_background(&self, project: &Path, final_read: bool, cancelled: &AtomicBool) -> Observation {
        self.observe_disk(project, final_read, ScanMode::Background, || cancelled.load(Ordering::Acquire))
    }

    fn prefetch_startup(&self, project: &Path, cancelled: &AtomicBool) {
        // Keep disk I/O out of the live observer lock so first redraw can fall back immediately.
        let prefetch = Self::default();
        if !matches!(prefetch.observe_background(project, false, cancelled), Observation::Ready { .. }) { return; }
        let mut observed = self.observed.lock().expect("font observer lock intact");
        if observed.is_none() && !cancelled.load(Ordering::Acquire) {
            *observed = prefetch.observed.into_inner().expect("font prefetch lock intact");
        }
    }

    fn inspect(&self, project: &Path, path: &Path, face: Option<u32>) -> Result<ImportView, FontIssue> {
        let name = relative(project, path)?;
        contained(project, &name)?;
        let persisted = AssetMeta::sidecar_path(path).is_file();
        let meta = if persisted {
            Some(AssetMeta::read(path, &name, ImporterKind::Font).map_err(|error| FontIssue { code: "SidecarInvalid", message: error.to_string() })?)
        } else { None };
        if meta.as_ref().is_some_and(|meta| meta.importer != ImporterKind::Font) {
            return Err(FontIssue { code: "SidecarInvalid", message: "Font sidecar uses another importer".into() });
        }
        let face = face.or_else(|| meta.as_ref().map(|meta| meta.font.face_index)).unwrap_or(0);
        let summary = FontSummary::read(path, FontImportSettings { face_index: face, ..Default::default() });
        let count = match &summary {
            Ok(summary) => summary.num_faces,
            Err(FontImportError::FaceIndexOutOfBounds { num_faces, .. }) => *num_faces,
            _ => 0,
        };
        let reference = FontRef { guid: meta.map(|meta| meta.guid), path: name };
        let faces = if count > 1 {
            let mut bytes = Vec::new();
            if let Ok(file) = fs::File::open(path) {
                let _ = file.take(me_asset::MAX_FONT_ASSET_BYTES as u64 + 1).read_to_end(&mut bytes);
            }
            (0..count).map(|face_index| FontSummary::from_bytes(path, &bytes, FontImportSettings { face_index, ..Default::default() })
                .map(|face| format!("{} ({:?} · {})", face.family_name, face.style, face.weight))
                .unwrap_or_else(|error| error.code().into())).collect()
        } else { Vec::new() };
        Ok(ImportView { selected_face: face, persisted, summary: summary.map(|summary| choose(reference, &summary)).map_err(issue), faces })
    }

    fn apply(&self, project: &Path, path: &Path, face: Option<u32>) -> Result<(), FontIssue> {
        let name = relative(project, path)?;
        contained(project, &name)?;
        let mut settings = if AssetMeta::sidecar_path(path).is_file() {
            AssetMeta::read(path, &name, ImporterKind::Font)
                .map(|meta| meta.font)
                .unwrap_or_default()
        } else {
            FontImportSettings::default()
        };
        settings.face_index = if let Some(face) = face { face } else { self.inspect(project, path, None)?.selected_face };
        me_asset::import_font(project, &name, settings).map_err(issue)?;
        self.invalidated.lock().expect("font invalidation lock intact").insert((project.to_owned(), name));
        Ok(())
    }

    fn apply_settings(&self, project: &Path, path: &Path, settings: FontImportSettings) -> Result<(), FontIssue> {
        let name = relative(project, path)?;
        contained(project, &name)?;
        me_asset::import_font(project, &name, settings).map_err(issue)?;
        self.invalidated.lock().expect("font invalidation lock intact").insert((project.to_owned(), name));
        Ok(())
    }

    fn choices(&self, app: &App) -> Vec<FontChoice> {
        app.world.get_resource::<PublishedIndex>().map_or_else(Vec::new, |index| index.index.sources().map(source_choice).collect())
    }

    fn resolve(&self, app: &App, reference: &FontRef) -> Result<FontChoice, FontIssue> {
        let index = app.world.get_resource::<PublishedIndex>().ok_or_else(|| FontIssue { code: "FileMissing", message: "Font index has not been published".into() })?;
        index.index.resolve(reference).map(source_choice).map_err(|error| FontIssue { code: error.code(), message: error.to_string() })
    }

    fn missing_glyphs(&self, app: &App, entity: Entity) -> Vec<char> {
        let Some(runtime) = app.world.get_resource::<me_ui_bridge::CanvasRuntime>() else { return Vec::new(); };
        let Some(index) = app.world.get_resource::<PublishedIndex>() else { return Vec::new(); };
        let frame = runtime.frame();
        let mut chain = Vec::new();
        for &key in frame.font_query(Some(entity)).stack.iter().chain(&index.project_stack) {
            if !chain.contains(&key) { chain.push(key); }
        }
        current_glyph_issues(frame.missing_glyphs(), entity.to_bits(), &chain)
    }

    fn specimen(&self, _: &Path, _: &Path, _: u32, _: &str, _: f32, _: Option<f32>) -> Result<Specimen, FontIssue> {
        Err(FontIssue { code: "FontPreviewUnavailable", message: "The isolated Canvas font shaper is unavailable.".into() })
    }
}

fn current_glyph_issues(issues: Vec<MissingGlyphDiagnostic>, bits: u64, chain: &[CanvasFontFaceKey]) -> Vec<char> {
    issues.into_iter().filter_map(|issue| (issue.entity_bits == bits && issue.tried_fonts.as_ref() == chain).then_some(issue.char_repr)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &[u8] = include_bytes!("../../../me-ui/assets/fonts/lucide.ttf");
    const REPLACEMENT: &[u8] = include_bytes!("../../../me-ui/assets/fonts/engine-builtin-sans.ttf");

    fn ready(assets: &FontAssets, project: &Path, final_read: bool) -> ([u8; 32], FontAssetIndex) {
        let Observation::Ready { fingerprint, .. } = assets.observe(project, final_read) else { panic!("expected a font snapshot"); };
        (fingerprint, assets.observed.lock().unwrap().as_ref().unwrap().index.clone())
    }

    #[test]
    fn first_observation_imports_fonts_and_updates_only_changed_entries() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let dir = project.join("assets/Fonts");
        fs::create_dir_all(&dir).unwrap();
        let font = dir.join("Original.ttf");
        let other = dir.join("Retained.ttf");
        fs::write(&font, FONT).unwrap();
        fs::write(&other, FONT).unwrap();
        let assets = FontAssets::default();
        let (initial, index) = ready(&assets, project, false);
        let original = index.sources().find(|source| source.path.ends_with("/Original.ttf")).unwrap().reference();
        let retained = index.sources().find(|source| source.path.ends_with("/Retained.ttf")).unwrap();
        assert!(AssetMeta::sidecar_path(&font).is_file());
        assert!(matches!(assets.observe(project, false), Observation::Unchanged));
        fs::write(dir.join("unrelated.bin"), b"other asset").unwrap();
        assert!(matches!(assets.observe(project, false), Observation::Unchanged));

        fs::write(&font, REPLACEMENT).unwrap();
        let (updated, index) = ready(&assets, project, false);
        assert_ne!(updated, initial);
        assert_eq!(index.resolve(&original).unwrap().bytes.as_ref(), REPLACEMENT);
        assert!(Arc::ptr_eq(&retained.bytes, &index.resolve(&retained.reference()).unwrap().bytes));

        let duplicate_dir = project.join("assets/Added");
        fs::create_dir(&duplicate_dir).unwrap();
        let duplicate = duplicate_dir.join("Copy.ttf");
        fs::copy(&font, &duplicate).unwrap();
        fs::copy(AssetMeta::sidecar_path(&font), AssetMeta::sidecar_path(&duplicate)).unwrap();
        let (_, index) = ready(&assets, project, false);
        assert!(matches!(index.resolve(&original), Err(FontAssetIssue::DuplicateGuid)));
        fs::remove_file(&font).unwrap();
        let (_, index) = ready(&assets, project, false);
        assert_eq!(index.resolve(&original).unwrap().path, "assets/Added/Copy.ttf");
        fs::remove_dir_all(duplicate_dir).unwrap();
        let (_, index) = ready(&assets, project, false);
        assert!(matches!(index.resolve(&original), Err(FontAssetIssue::FileMissing)));
    }

    #[test]
    fn corrupt_write_retries_then_recovers_with_stable_identity() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        fs::create_dir(project.join("assets")).unwrap();
        let font = project.join("assets/Test.ttf");
        fs::write(&font, FONT).unwrap();
        let assets = FontAssets::default();
        let (valid, index) = ready(&assets, project, false);
        let reference = index.sources().next().unwrap().reference();
        fs::write(&font, b"bad").unwrap();
        for _ in 0..2 { assert!(matches!(assets.observe(project, false), Observation::PendingWrite)); }
        let (invalid, index) = ready(&assets, project, true);
        assert_ne!(valid, invalid);
        assert!(matches!(index.resolve(&reference), Err(FontAssetIssue::CorruptFontBinary)));
        assert!(matches!(assets.observe(project, false), Observation::Unchanged));
        fs::write(&font, FONT).unwrap();
        let (restored, index) = ready(&assets, project, false);
        assert_eq!(restored, valid);
        assert_eq!(index.resolve(&reference).unwrap().reference(), reference);
    }

    #[test]
    fn a_requested_observation_recreates_an_unpublished_background_snapshot() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        fs::create_dir(project.join("assets")).unwrap();
        fs::write(project.join("assets/Test.ttf"), FONT).unwrap();
        me_asset::import_font(project, "assets/Test.ttf", FontImportSettings::default()).unwrap();
        let assets = FontAssets::default();
        let Observation::Ready { fingerprint: discarded, .. } = assets.observe_background(project, false, &AtomicBool::new(false)) else {
            panic!("expected a background font snapshot");
        };
        assert!(matches!(assets.observe(project, false), Observation::Unchanged));
        assert!(matches!(assets.observe_requested(project, false), Observation::Ready { fingerprint, .. } if fingerprint == discarded));
    }

    #[test]
    fn startup_prefetch_reuses_unchanged_font_bytes_and_rechecks_changed_fonts() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        fs::create_dir(project.join("assets")).unwrap();
        for file in ["Changed.ttf", "Retained.ttf"] {
            let relative = format!("assets/{file}");
            fs::write(project.join(&relative), FONT).unwrap();
            me_asset::import_font(project, &relative, FontImportSettings::default()).unwrap();
        }
        let assets = FontAssets::default();
        assets.prefetch_startup(project, &AtomicBool::new(false));
        let cached = assets.observed.lock().unwrap().as_ref().unwrap().index.clone();
        let retained = cached.sources().find(|source| source.path.ends_with("/Retained.ttf")).unwrap();
        fs::write(project.join("assets/Changed.ttf"), REPLACEMENT).unwrap();

        assert!(matches!(assets.observe_requested(project, false), Observation::Ready { .. }));
        let observed = assets.observed.lock().unwrap();
        let index = &observed.as_ref().unwrap().index;
        assert!(Arc::ptr_eq(&retained.bytes, &index.resolve(&retained.reference()).unwrap().bytes));
        assert_eq!(index.sources().find(|source| source.path.ends_with("/Changed.ttf")).unwrap().bytes.as_ref(), REPLACEMENT);
    }

    #[test]
    fn startup_prefetch_leaves_missing_sidecars_to_the_requested_observation() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        fs::create_dir(project.join("assets")).unwrap();
        let font = project.join("assets/Test.ttf");
        fs::write(&font, FONT).unwrap();
        let assets = FontAssets::default();
        let observed = assets.observed.lock().unwrap();
        std::thread::scope(|scope| {
            let (done, result) = std::sync::mpsc::channel();
            let worker = &assets;
            scope.spawn(move || {
                worker.prefetch_startup(project, &AtomicBool::new(false));
                done.send(()).unwrap();
            });
            let completed = result.recv_timeout(std::time::Duration::from_secs(2));
            assert!(observed.is_none());
            drop(observed);
            completed.unwrap();
        });
        let sidecar = AssetMeta::sidecar_path(&font);
        assert!(!sidecar.exists());
        assert!(matches!(assets.observe_requested(project, false), Observation::Ready { .. }));
        assert!(sidecar.exists());
    }

    #[test]
    fn background_import_rechecks_a_moved_font_on_the_editor_thread() {
        use super::super::{RETRY_DELAY, Watcher};
        use std::{sync::mpsc, time::{Duration, Instant}};

        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let dir = project.join("assets");
        let mut watcher = Watcher::default();
        let (wake, woke) = mpsc::channel();
        watcher.enable_background(move || { let _ = wake.send(()); });
        let assets = Arc::new(FontAssets::default());
        let now = Instant::now();
        assert!(matches!(assets.observe_background(project, false, &AtomicBool::new(false)), Observation::Ready { .. }));
        assert!(!dir.exists());
        assert!(watcher.poll_frame(project, now, assets.clone()).is_some());
        fs::create_dir(&dir).unwrap();
        let original = dir.join("Original.ttf");
        fs::write(&original, FONT).unwrap();
        let poll = now + RETRY_DELAY;
        assert!(watcher.poll_frame(project, poll, assets.clone()).is_none());
        woke.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!AssetMeta::sidecar_path(&original).exists());
        let moved = dir.join("Moved.ttf");
        fs::rename(&original, &moved).unwrap();

        assert!(watcher.poll_frame(project, poll, assets.clone()).is_some());
        assert!(!AssetMeta::sidecar_path(&original).exists());
        assert!(AssetMeta::sidecar_path(&moved).is_file());
        assert_eq!(assets.observed.lock().unwrap().as_ref().unwrap().index.sources().next().unwrap().path, "assets/Moved.ttf");
    }

    #[test]
    fn changing_projects_discards_a_queued_import() {
        use super::super::{RETRY_DELAY, Watcher};
        use std::{sync::mpsc, time::{Duration, Instant}};

        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let old = stage.path().join("old");
        let new = stage.path().join("new");
        fs::create_dir_all(old.join("assets")).unwrap();
        fs::create_dir_all(new.join("assets")).unwrap();
        let original = old.join("assets/Test.ttf");
        let current = new.join("assets/Test.ttf");
        fs::write(&original, FONT).unwrap();
        fs::write(&current, FONT).unwrap();
        let (wake, woke) = mpsc::channel();
        let mut watcher = Watcher::default();
        watcher.enable_background(move || { let _ = wake.send(()); });
        let assets = Arc::new(FontAssets::default());
        let now = Instant::now();
        assert!(watcher.poll_frame(&old, now, assets.clone()).is_some());
        // Use a known font so the worker queues import independently of directory discovery.
        fs::remove_file(AssetMeta::sidecar_path(&original)).unwrap();
        let poll = now + RETRY_DELAY;
        assert!(watcher.poll_frame(&old, poll, assets.clone()).is_none());
        woke.recv_timeout(Duration::from_secs(2)).unwrap();

        assert!(watcher.poll_frame(&new, poll, assets).is_some());
        assert!(!AssetMeta::sidecar_path(&original).exists());
        assert!(AssetMeta::sidecar_path(&current).is_file());
    }

    #[test]
    fn font_card_filters_history_after_local_fallback_edit() {
        let primary = CanvasFontFaceKey { guid: me_base::AssetGuid::from_hash(b"primary"), face_index: 0 };
        let fallback = CanvasFontFaceKey { guid: me_base::AssetGuid::from_hash(b"fallback"), face_index: 0 };
        let issue = MissingGlyphDiagnostic { entity_or_context: "label".into(), entity_bits: 7, font_stack_hash: 4,
            codepoint: '龘' as u32, char_repr: '龘', tried_fonts: vec![primary].into() };
        assert_eq!(current_glyph_issues(vec![issue.clone()], 7, &[primary]), ['龘']);
        assert!(current_glyph_issues(vec![issue], 7, &[primary, fallback]).is_empty());
    }
}
