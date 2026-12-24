//! Adapter for the shared disk font index and importer.

use super::{EditorFontBridge, FontBackend, FontChoice, FontIssue, FontRef, FontSnapshot, ImportView, Observation, Specimen};
use crate::compositor::EditorCompositor;
use me_app::App;
use me_asset::{AssetMeta, FontAssetIndex, FontAssetIssue, FontAssetSource, FontImportError, FontImportSettings, FontSummary, ImporterKind};
use me_ecs::{Entity, Resource, bevy_ecs};
use me_ui::{CanvasFontFaceKey, MissingGlyphDiagnostic};
use std::{fs, io::Read, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::SystemTime};

#[derive(Default)]
struct FontAssets {
    observed: Mutex<Option<(PathBuf, Vec<FileStamp>)>>,
}

#[derive(Debug, Eq, PartialEq)]
struct FileStamp {
    path: PathBuf,
    value: Option<(u64, SystemTime)>,
}

impl FileStamp {
    fn read(path: PathBuf) -> Self { Self { value: stamp(&path), path } }
    fn current(&self) -> bool { self.value == stamp(&self.path) }
}

#[derive(Resource)]
struct PublishedIndex { index: Arc<FontAssetIndex>, project_stack: Vec<CanvasFontFaceKey> }

pub(crate) fn mount(app: &mut App) { app.world.insert_resource(EditorFontBridge(Arc::new(FontAssets::default()))); }

#[cfg(test)]
pub(crate) fn mount_test_index(app: &mut App, root: &Path) {
    mount(app);
    let index = Arc::new(FontAssetIndex::scan(root).unwrap());
    app.world.insert_resource(PublishedIndex { index, project_stack: Vec::new() });
}

struct Snapshot { index: Arc<FontAssetIndex>, settings: me_project::ProjectFontSettings }
impl FontSnapshot for Snapshot {
    fn publish(self: Box<Self>, app: &mut App, compositor: &mut EditorCompositor, _: u64) {
        let project_stack = self.settings.ordered_refs().filter_map(|reference| self.index.resolve(reference).ok())
            .map(|source| CanvasFontFaceKey { guid: source.key.guid, face_index: source.key.face_index }).collect();
        compositor.publish_canvas_fonts(app, self.index.clone(), self.settings);
        app.world.insert_resource(PublishedIndex { index: self.index, project_stack });
    }
}

fn font_paths(dir: &Path, paths: &mut Vec<PathBuf>, stamps: &mut Vec<FileStamp>) {
    stamps.push(FileStamp::read(dir.to_owned()));
    if !fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.is_dir() && !reparse(&metadata)) { return; }
    let Ok(read) = fs::read_dir(dir) else { return; };
    for entry in read.flatten().filter(me_project::asset_entry_visible) {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) { font_paths(&path, paths, stamps); }
        else if me_asset::is_font_asset(&path) { paths.push(path); }
    }
}

fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; metadata.file_attributes() & 0x400 != 0 }
    #[cfg(not(windows))]
    { metadata.is_symlink() }
}

fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = fs::symlink_metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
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

impl FontBackend for FontAssets {
    fn observe(&self, project: &Path, final_read: bool) -> Observation {
        let mut seen = self.observed.lock().expect("font observer lock intact");
        if seen.as_ref().is_some_and(|(root, previous)| root == project && previous.iter().all(FileStamp::current)) { return Observation::Unchanged; }
        let mut paths = Vec::new();
        let mut stamps = Vec::new();
        font_paths(&me_project::asset_mount(project), &mut paths, &mut stamps);
        paths.sort();
        for path in &paths {
            stamps.push(FileStamp::read(path.clone()));
            stamps.push(FileStamp::read(AssetMeta::sidecar_path(path)));
        }
        let settings = project.join(me_project::PROJECT_FONT_SETTINGS_REL_PATH);
        stamps.push(FileStamp::read(settings.clone()));
        if let Some(parent) = settings.parent() { stamps.push(FileStamp::read(parent.to_owned())); }
        let Ok(mut index) = FontAssetIndex::scan(project) else { return Observation::PendingWrite; };
        let mut imported = false;
        let mut pending = false;
        for path in &paths {
            let Ok(path_hint) = relative(project, path) else { continue; };
            let reference = FontRef { guid: None, path: path_hint };
            match index.resolve(&reference) {
                Err(FontAssetIssue::SidecarMissing) => {
                    match me_asset::import_font(project, &reference.path, FontImportSettings::default()) {
                        Ok(_) => imported = true,
                        Err(FontImportError::CorruptFontData | FontImportError::Io(_)) => pending = true,
                        Err(_) => {}
                    }
                }
                Err(FontAssetIssue::CorruptFontBinary | FontAssetIssue::SidecarInvalid) => pending = true,
                _ => {}
            }
        }
        if pending && !final_read { return Observation::PendingWrite; }
        if imported {
            let Ok(updated) = FontAssetIndex::scan(project) else { return Observation::PendingWrite; };
            index = updated;
        }
        let mut hash = blake3::Hasher::new();
        if let Ok(bytes) = fs::read(settings) { hash.update(&bytes); }
        for path in &paths {
            let Ok(path) = relative(project, path) else { continue; };
            let reference = FontRef { guid: None, path };
            hash.update(&(reference.path.len() as u64).to_le_bytes());
            hash.update(reference.path.as_bytes());
            match index.resolve(&reference) {
                Ok(font) => {
                    hash.update(font.key.guid.as_bytes());
                    hash.update(&font.key.face_index.to_le_bytes());
                    hash.update(&font.content_hash);
                }
                Err(issue) => { hash.update(issue.to_string().as_bytes()); }
            }
        }
        *seen = Some((project.to_owned(), stamps));
        Observation::Ready { fingerprint: *hash.finalize().as_bytes(), snapshot: Box::new(Snapshot { index: Arc::new(index), settings: me_project::ProjectFontSettings::load_state(project).for_runtime().0 }) }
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
        let summary = FontSummary::read(path, FontImportSettings { face_index: face });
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
            (0..count).map(|face_index| FontSummary::from_bytes(path, &bytes, FontImportSettings { face_index })
                .map(|face| format!("{} ({:?} · {})", face.family_name, face.style, face.weight))
                .unwrap_or_else(|error| error.code().into())).collect()
        } else { Vec::new() };
        Ok(ImportView { selected_face: face, persisted, summary: summary.map(|summary| choose(reference, &summary)).map_err(issue), faces })
    }

    fn apply(&self, project: &Path, path: &Path, face: Option<u32>) -> Result<(), FontIssue> {
        let name = relative(project, path)?;
        contained(project, &name)?;
        let face_index = if let Some(face) = face { face } else { self.inspect(project, path, None)?.selected_face };
        me_asset::import_font(project, &name, FontImportSettings { face_index }).map(|_| ()).map_err(issue)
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
