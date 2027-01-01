//! Font Importer draft, collection selection and isolated specimen preview.

use crate::{font_watcher::{self as bridge, FontIssue, ImportView, Specimen}, inspector_font_ui::widgets::*, kit, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_render::SceneRenderer;
use me_ui::{FlexDir, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
pub(crate) mod painter;
#[cfg(test)]
mod tests;
use std::path::{Path, PathBuf};
use winit::keyboard::KeyCode;

const SAMPLE: &str = "Play 按钮测试 OK · 0123456789";
const FACE_PICK: &str = "FontImportFacePicker";
pub(crate) const SPECIMEN: &str = "FontSpecimenTextInput";

pub(crate) fn supported(ext: &str) -> bool { ["ttf", "otf", "ttc", "otc"].iter().any(|kind| ext.eq_ignore_ascii_case(kind)) }
pub(crate) fn recognizes(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| supported(ext) ||
        ["woff", "woff2", "fon", "fnt", "eot", "bdf", "pcf", "pfb", "dfont"].iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
}

struct Draft {
    path: PathBuf,
    saved: u32,
    face: u32,
    saved_sdf: me_asset::FontImportSettings,
    sdf: me_asset::FontImportSettings,
    view: ImportView,
    issue: Option<FontIssue>,
}

fn read_sdf_settings(root: &Path, path: &Path) -> me_asset::FontImportSettings {
    if !me_asset::AssetMeta::sidecar_path(path).is_file() {
        return me_asset::FontImportSettings::default();
    }
    let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    me_asset::AssetMeta::read(path, &rel, me_asset::ImporterKind::Font)
        .map(|meta| meta.font)
        .unwrap_or_default()
}

pub(crate) struct FontImporter {
    draft: Option<Draft>,
    pending: Option<crate::project_panel::hit::Deferred>,
    invalidated: bool,
    specimen: String,
    size: f32,
    wrap: bool,
    preview_focus: bool,
    replace_text: bool,
    face_page: usize,
    pub(crate) rendered_metrics: Option<Specimen>,
}

impl Default for FontImporter {
    fn default() -> Self {
        Self { draft: None, pending: None, invalidated: false, specimen: SAMPLE.into(), size: 20.0,
            wrap: true, preview_focus: false, replace_text: false, face_page: 0, rendered_metrics: None }
    }
}

impl FontImporter {
    pub fn invalidate(&mut self) { self.invalidated = true; self.rendered_metrics = None; }

    pub fn renamed(&mut self, old: &Path, new: &Path) {
        if let Some(draft) = self.draft.as_mut() && let Ok(suffix) = draft.path.strip_prefix(old) {
            draft.path = if suffix.as_os_str().is_empty() { new.to_owned() } else { new.join(suffix) };
        }
        self.invalidate();
    }

    fn dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.face != draft.saved || draft.sdf != draft.saved_sdf)
    }

    pub(crate) fn dirty_under(&self, target: &Path) -> bool {
        self.dirty() && self.draft.as_ref().is_some_and(|draft| draft.path.starts_with(target))
    }
}

fn issue(code: &'static str, message: impl Into<String>) -> FontIssue { FontIssue { code, message: message.into() } }

fn inspect(app: &App, root: &Path, path: &Path, face: Option<u32>) -> ImportView {
    let read = if !path.extension().and_then(|ext| ext.to_str()).is_some_and(supported) {
        Err(issue("UnsupportedFontFormat", "Use a TTF, OTF, TTC or OTC vector font."))
    } else if let Some(backend) = bridge::backend(app) { backend.inspect(root, path, face) }
    else { Err(issue("FontBridgeUnavailable", "The shared font importer is unavailable.")) };
    read.unwrap_or_else(|error| ImportView { selected_face: face.unwrap_or(0), persisted: false, summary: Err(error), faces: Vec::new() })
}

pub(crate) fn sync(state: &mut EditorState, app: &App) {
    let Some(path) = state.selected_asset.clone().filter(|path| recognizes(path)) else {
        if state.font_import.draft.is_some() { state.font_import = FontImporter::default(); }
        return;
    };
    let same = state.font_import.draft.as_ref().is_some_and(|draft| draft.path == path);
    if same && (!state.font_import.invalidated || state.font_import.dirty()) { return; }
    if !same { state.font_import = FontImporter::default(); state.insp_scroll = 0.0; }
    state.font_import.invalidated = false;
    let mut view = inspect(app, &state.project_root, &path, None);
    let mut error = None;
    if !state.is_playing && !view.persisted && view.summary.is_ok() && let Some(backend) = bridge::backend(app) {
        match backend.apply(&state.project_root, &path, None) {
            Ok(()) => {
                state.font_watcher.request();
                view = inspect(app, &state.project_root, &path, None);
            }
            Err(issue) => error = Some(issue),
        }
    }
    let sdf = read_sdf_settings(&state.project_root, &path);
    state.font_import.draft = Some(Draft { path, saved: view.selected_face, face: view.selected_face, saved_sdf: sdf, sdf, view, issue: error });
}

fn face(state: &mut EditorState, app: &App, next: u32) {
    let Some(draft) = state.font_import.draft.as_mut() else { return; };
    if next == draft.face { return; }
    state.font_import.rendered_metrics = None;
    draft.face = next;
    draft.issue = None;
    draft.view = inspect(app, &state.project_root, &draft.path, Some(next));
}

fn revert(state: &mut EditorState, app: &App) {
    let Some(draft) = state.font_import.draft.as_mut() else { return };
    draft.view = inspect(app, &state.project_root, &draft.path, None);
    draft.face = draft.view.selected_face;
    draft.saved = draft.face;
    let sdf = read_sdf_settings(&state.project_root, &draft.path);
    draft.saved_sdf = sdf;
    draft.sdf = sdf;
    draft.issue = None;
    state.font_import.rendered_metrics = None;
}

fn apply(state: &mut EditorState, app: &App, desired: Option<u32>) -> bool {
    if state.is_playing { return false; }
    let Some(backend) = bridge::backend(app) else { return false };
    let Some(draft) = state.font_import.draft.as_mut() else { return false };
    state.font_import.rendered_metrics = None;
    let result = match desired {
        Some(target_face) => {
            let settings = me_asset::FontImportSettings { face_index: target_face, ..draft.sdf };
            backend.apply_settings(&state.project_root, &draft.path, settings)
        }
        None => backend.apply(&state.project_root, &draft.path, None),
    };
    match result {
        Ok(()) => {
            draft.view = inspect(app, &state.project_root, &draft.path, None);
            draft.face = draft.view.selected_face;
            draft.saved = draft.face;
            let saved_sdf = read_sdf_settings(&state.project_root, &draft.path);
            draft.saved_sdf = saved_sdf;
            draft.sdf = saved_sdf;
            draft.issue = None;
            state.font_watcher.request();
            true
        }
        Err(error) => {
            draft.view = inspect(app, &state.project_root, &draft.path, Some(draft.face));
            draft.issue = Some(error);
            false
        }
    }
}

fn selected_dirty(state: &EditorState) -> bool {
    state.font_import.draft.as_ref().is_some_and(|draft|
        (draft.face != draft.saved || draft.sdf != draft.saved_sdf) && state.selected_asset.as_ref() == Some(&draft.path))
}

fn prompt_leave(state: &mut EditorState, next: crate::project_panel::hit::Deferred) {
    state.font_import.pending = Some(next);
    state.font_import.preview_focus = false;
    state.font_import.replace_text = false;
    state.ime_preedit.clear();
    state.focus_panel = FocusPanel::Project;
    state.font_ui.focus = Some("FontDraftPromptStayBtn".into());
    state.insp_scroll = 0.0;
    state.close_menus();
}

pub(crate) fn guard_dynamic(id: &str, double: bool, state: &mut EditorState) -> bool {
    if !selected_dirty(state) { return false; }
    let next = if let Some(entry) = crate::canvas_ops::project_drag_asset(state, id) {
        if !entry.is_dir && Some(&entry.path) == state.selected_asset.as_ref() { return false; }
        true
    } else { ["EntityRow_", "ProjDir_", "Crumb_", "Fav_"].iter().any(|prefix| id.starts_with(prefix)) || matches!(id, "HierSceneRoot" | "HierarchyBody" | "HierarchyNoResults" | "AssetDir_Root" | "ProjDir_Root") };
    if next { prompt_leave(state, crate::project_panel::hit::Deferred::click(state, id, double)); }
    next
}

pub(crate) fn guard_slice(state: &mut EditorState, path: &Path, slice_id: u32) -> bool {
    use crate::project_panel::hit::Context;
    if !selected_dirty(state) { return false; }
    let target = if slice_id == 0 {
        Context::asset(path.to_owned(), false, [0.0; 2])
    } else {
        let Some(source) = state.project_sprite_sources.get(path) else { return true };
        let key = me_asset::SpriteKey { guid: source.guid, slice_id };
        Context::slice(path.to_owned(), key, [0.0; 2])
    };
    guard_project_context(state, &target.for_selection())
}

pub(crate) fn guard_project_context(state: &mut EditorState, context: &crate::project_panel::hit::Context) -> bool {
    if context.path() == state.selected_asset.as_deref() || !selected_dirty(state) { return false; }
    prompt_leave(state, crate::project_panel::hit::Deferred::Context(context.clone()));
    true
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, width: f32, height: f32) -> UiNodeId {
    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, fill_color: pk::SIDE, ..Default::default() });
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() });
    tree.add_child(outer, body);
    let w = (width - 16.0).max(80.0);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(w), direction: FlexDir::Column, gap: 5.0,
        absolute_pos: Some([8.0, 8.0 - state.insp_scroll.max(0.0)]), ..Default::default() });
    tree.add_child(body, content);
    font_title(tree, content, "FontImportTitle", "Font Importer");
    let Some(draft) = state.font_import.draft.as_ref().filter(|draft| draft.path == path) else { return outer; };
    let dirty = state.font_import.dirty();
    if state.font_import.pending.is_some() {
        leave_card(tree, content, state, w);
        if let Some(error) = &draft.issue { label(tree, content, "FontDraftLeaveError", &error.message, pk::ERR); }
        return outer;
    }
    if let Some(error) = draft.issue.as_ref().or(draft.view.summary.as_ref().err()) { error_card(tree, content, state, error, w); }
    let count = draft.view.faces.len().max(draft.view.summary.as_ref().map_or(0, |summary| summary.count as usize));
    if count == 1 { label(tree, content, "FontFaceLockedBox", "0 (Single Face · 1 of 1)", pk::MUTED); }
    if count > 1 {
        label(tree, content, "FontFaceHeading", "Collection Face", pk::TEXT);
        let line = row(tree, content, "FontFaceRow", 24.0, 4.0);
        button(tree, state, line, FACE_PICK, &format!("#{} · {} faces", draft.face, count), None, !state.is_playing, false);
        button(tree, state, line, "FontFacePrevBtn", "‹", Some(22.0), !state.is_playing && draft.face > 0, false);
        button(tree, state, line, "FontFaceNextBtn", "›", Some(22.0), !state.is_playing && (draft.face as usize + 1) < count, false);
    }
    if dirty { label(tree, content, "FontImportUnapplied", "● Unapplied", pk::WARN); }
    let sdf_row = row(tree, content, "FontSdfRow", 24.0, 4.0);
    button(tree, state, sdf_row, "FontSdfToggle",
        if draft.sdf.sdf_enabled { "☑ SDF Enabled" } else { "☐ SDF Enabled" }, None, !state.is_playing, draft.sdf.sdf_enabled);
    if draft.sdf.sdf_enabled {
        let size_row = row(tree, content, "FontSdfSizeRow", 24.0, 4.0);
        label(tree, size_row, "FontSdfSizeLabel", &format!("SDF Glyph Size  {}", draft.sdf.effective_sdf_glyph_size()), pk::HI);
        button(tree, state, size_row, "FontSdfSizeDecBtn", "−", Some(22.0), !state.is_playing, false);
        button(tree, state, size_row, "FontSdfSizeIncBtn", "+", Some(22.0), !state.is_playing, false);
        let spread_row = row(tree, content, "FontSdfSpreadRow", 24.0, 4.0);
        label(tree, spread_row, "FontSdfSpreadLabel", &format!("SDF Spread  {}", draft.sdf.effective_sdf_spread()), pk::HI);
        button(tree, state, spread_row, "FontSdfSpreadDecBtn", "−", Some(22.0), !state.is_playing, false);
        button(tree, state, spread_row, "FontSdfSpreadIncBtn", "+", Some(22.0), !state.is_playing, false);
    }
    let actions = row(tree, content, "FontApplyRow", 24.0, 6.0);
    button(tree, state, actions, "FontImportRevertBtn", "Revert", None, dirty && !state.is_playing, false);
    button(tree, state, actions, "FontImportApplyBtn", "Apply", None, dirty && !state.is_playing, true);
    if let Ok(summary) = &draft.view.summary {
        for ((id, title), value) in [
            ("FontSum_Family", "Family"), ("FontSum_PostScript", "PostScript"), ("FontSum_StyleWeight", "Style / Weight"), ("FontSum_Outline", "Outline"),
            ("FontSum_Upem", "Units per em"), ("FontSum_Metrics", "Metrics"), ("FontSum_Glyphs", "Glyphs"), ("FontSum_FsType", "Embedding"),
        ].into_iter().zip(&summary.fields) {
            label(tree, content, id, &format!("{title}  {value}"), if id == "FontSum_FsType" && summary.restricted { pk::WARN } else { pk::HI });
        }
        if summary.restricted {
            let warning = card(tree, content, "FontFsTypeWarnCard", pk::WARN, WARN_BG);
            label(tree, warning, "FontFsTypeWarnCard::message", "Restricted embedding. Standalone Build will reject this face.", pk::WARN);
        }
        preview(tree, content, app, state, draft, w);
    }
    outer
}

fn error_card(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, error: &FontIssue, width: f32) {
    let card = card(tree, parent, "FontImportErrorCard", pk::ERR, ERROR_BG);
    label(tree, card, "FontImportErrorCard::code", error.code, pk::ERR);
    label(tree, card, "FontImportErrorCard::reason", &error.message, pk::HI);
    if error.code == "FaceIndexOutOfBounds" {
        button(tree, state, card, "FontResetFaceZeroBtn", "Reset Face Index to 0 & Apply", Some(width - 16.0), !state.is_playing, true);
    }
    button(tree, state, card, "FontReimportBtn", "Reimport", Some(width - 16.0), !state.is_playing, false);
    button(tree, state, card, "AssetRevealBtn", "Show in Explorer", Some(width - 16.0), true, false);
}

fn leave_card(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let card = card(tree, parent, "FontUnsavedBanner", pk::WARN, WARN_BG);
    label(tree, card, "FontUnsavedBanner::status", "Apply changes before leaving?", pk::WARN);
    for (id, text) in [("FontDraftPromptApplyBtn", "Apply"), ("FontDraftPromptDiscardBtn", "Discard"), ("FontDraftPromptStayBtn", "Stay")] {
        button(tree, state, card, id, text, Some(width - 16.0), !state.is_playing || id != "FontDraftPromptApplyBtn", id == "FontDraftPromptApplyBtn");
    }
}

fn preview(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, draft: &Draft, width: f32) {
    let session = &state.font_import;
    let line = row(tree, parent, "FontSpecimenHeader", 24.0, 4.0);
    label(tree, line, "FontSpecimenHeader::label", "Font Specimen Preview", pk::HI);
    button(tree, state, line, "FontSpecimenResetBtn", "Reset", Some(48.0), true, false);
    let entry = kit::search_box(tree, SPECIMEN, &session.specimen, "Sample text", session.preview_focus, &state.ime_preedit);
    tree.get_mut(entry).expect("specimen input exists").style.height = Some(24.0);
    tree.add_child(parent, entry);
    let sizes = row(tree, parent, "FontSpecimenSizes", 24.0, 4.0);
    for n in [14, 20, 32] {
        button(tree, state, sizes, &format!("FontSpecimenSize{n}Btn"), &format!("{n} px"), None, true, session.size == n as f32);
    }
    let wrap = row(tree, parent, "FontSpecimenWrapRow", 24.0, 0.0);
    button(tree, state, wrap, "FontSpecimenWrapToggle", if session.wrap { "☑ Wrap" } else { "☐ Wrap" }, None, true, false);
    let body = tree.spawn("FontSpecimenBox", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(92.0), clip_children: true,
        fill_color: [20.0 / 255.0, 24.0 / 255.0, 32.0 / 255.0, 1.0], corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, body);
    let sample = bridge::backend(app).and_then(|host|
        host.specimen(&state.project_root, &draft.path, draft.face, &session.specimen, session.size, session.wrap.then_some(width - 16.0)).ok());
    if let Some(sample) = sample.as_ref().or(session.rendered_metrics.as_ref()) { draw_specimen(tree, body, parent, sample, width); }
}

fn draw_specimen(tree: &mut UiTree, body: UiNodeId, parent: UiNodeId, sample: &Specimen, width: f32) {
    let line = tree.spawn("FontSpecimenBox::baseline_0", WidgetKind::Panel,
        UiStyle { absolute_pos: Some([8.0, 8.0 + sample.baseline]), width: Some(width - 16.0), height: Some(1.0),
            corner_radius: 0.0, fill_color: pk::IC_CANVAS, hit_test_transparent: true, ..Default::default() });
    tree.add_child(body, line);
    for (i, [x, y, w, h]) in sample.segments.iter().copied().take(4096).enumerate() {
        if ![x, y, w, h].into_iter().all(f32::is_finite) || w <= 0.0 || h <= 0.0 { continue; }
        let ink = tree.spawn(format!("FontSpecimenBox::ink_{i}"), WidgetKind::Panel, UiStyle { absolute_pos: Some([x + 8.0, y + 8.0]),
            width: Some(w), height: Some(h), corner_radius: 0.0, fill_color: pk::WHITE, hit_test_transparent: true, ..Default::default() });
        tree.add_child(body, ink);
    }
    let missing = sample.missing.iter().take(3).map(|&c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" ");
    label(tree, parent, "FontSpecimenMetrics", &format!("{} covered · {} missing  {missing}", sample.covered, sample.missing.len()),
        if sample.missing.is_empty() { pk::OK } else { pk::WARN });
}

pub(crate) fn sample_request<'a>(state: &'a EditorState, tree: &UiTree) -> Option<painter::Request<'a>> {
    let draft = state.font_import.draft.as_ref().filter(|draft| draft.view.summary.is_ok())?;
    let outer = find_rect(tree, "FontSpecimenBox")?;
    let inspector = find_rect(tree, "InspectorBody")?;
    let s = tree.scale_factor;
    let rect = UiRect { x: (outer.x + 8.0) * s, y: (outer.y + 8.0) * s, width: (outer.width - 16.0) * s, height: (outer.height - 16.0) * s };
    let clip = [rect.x.max(inspector.x * s), rect.y.max(inspector.y * s),
        (rect.x + rect.width).min((inspector.x + inspector.width) * s), (rect.y + rect.height).min((inspector.y + inspector.height) * s)];
    (clip[2] > clip[0] && clip[3] > clip[1]).then_some(painter::Request {
        path: &draft.path, face: draft.face, epoch: state.font_watcher.epoch(), text: &state.font_import.specimen,
        size: state.font_import.size * s, wrap: state.font_import.wrap, rect, clip,
    })
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) -> bool {
    if state.open_menu != OpenMenu::CanvasPicker || state.canvas_picker.as_deref() != Some(FACE_PICK) { return false; }
    let Some(rect) = find_rect(tree, FACE_PICK) else { return true; };
    let Some(draft) = state.font_import.draft.as_ref() else { return true; };
    let faces = &draft.view.faces;
    let page = state.font_import.face_page.min(faces.len().saturating_sub(1) / 14);
    let first = page * 14;
    let visible = &faces[first..(first + 14).min(faces.len())];
    let h = visible.len() as f32 * 24.0 + if faces.len() > 14 { 34.0 } else { 6.0 };
    let w = width.min(300.0);
    let popup = tree.spawn("FontImportCollectionPopover", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect.x.min(width - w), (rect.y + rect.height).min((height - h).max(0.0))]), width: Some(w), height: Some(h),
        direction: FlexDir::Column, gap: 0.0, padding: 3.0, fill_color: pk::SIDE, popup: true, overlay: true, ..Default::default() });
    tree.add_child(root, popup);
    for (i, name) in visible.iter().enumerate() {
        button(tree, state, popup, &format!("FontImportFace_{}", first + i), &format!("#{} · {name}", first + i), Some(w - 8.0), true, false);
    }
    if faces.len() > 14 {
        let actions = row(tree, popup, "FontImportPages", 24.0, 4.0);
        button(tree, state, actions, "FontImportPagePrev", "Previous", None, page > 0, false);
        button(tree, state, actions, "FontImportPageNext", "Next", None, first + 14 < faces.len(), false);
    }
    true
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
    if !id.starts_with("Font") { return false; }
    let Some(draft) = &state.font_import.draft else { return false; };
    if state.selected_asset.as_ref() != Some(&draft.path) { return false; }
    let (current, count) = (draft.face, draft.view.faces.len());
    let prompt = id.starts_with("FontDraftPrompt");
    if state.font_import.pending.is_some() != prompt { return true; }
    state.font_ui.focus = Some(id.into());
    if !id.starts_with("FontSpecimen") { state.font_import.preview_focus = false; }
    if state.is_playing && !id.starts_with("FontSpecimen")
        && !matches!(id, "FontDraftPromptStayBtn" | "FontDraftPromptDiscardBtn") { return true; }
    if id.starts_with("FontSpecimen") && id != SPECIMEN { state.font_import.rendered_metrics = None; }
    match id {
        "FontDraftPromptStayBtn" => { state.font_import.pending = None; state.font_ui.focus = Some(FACE_PICK.into()); }
        "FontDraftPromptApplyBtn" | "FontDraftPromptDiscardBtn" => {
            if !state.font_import.pending.as_ref().is_some_and(|next| next.available(state, app)) {
                state.font_import.pending = None;
                state.status_message = "Leave target unavailable. Font draft kept.".into();
                return true;
            }
            if id == "FontDraftPromptApplyBtn" && !apply(state, app, Some(current)) { return true; }
            if id == "FontDraftPromptDiscardBtn" { revert(state, app); }
            if let Some(next) = state.font_import.pending.take() {
                next.run(state, app, renderer);
            }
        }
        "FontImportApplyBtn" if state.font_import.dirty() => { apply(state, app, Some(current)); }
        "FontImportApplyBtn" => {}
        "FontImportRevertBtn" => revert(state, app),
        "FontResetFaceZeroBtn" => { apply(state, app, Some(0)); }
        "FontReimportBtn" => {
            let dirty = state.font_import.dirty();
            let draft_sdf = state.font_import.draft.as_ref().map(|d| d.sdf);
            if apply(state, app, None) {
                if dirty {
                    face(state, app, current);
                    if let (Some(d), Some(sdf)) = (state.font_import.draft.as_mut(), draft_sdf) { d.sdf = sdf; }
                }
                state.font_import.invalidate();
            }
        }
        FACE_PICK => {
            let page = current as usize / 14;
            state.close_menus();
            state.canvas_picker = Some(FACE_PICK.into());
            state.open_menu = OpenMenu::CanvasPicker;
            state.font_import.face_page = page;
        }
        "FontImportPagePrev" => state.font_import.face_page = state.font_import.face_page.saturating_sub(1),
        "FontImportPageNext" => state.font_import.face_page += 1,
        "FontFacePrevBtn" => face(state, app, current.saturating_sub(1)),
        "FontFaceNextBtn" if current as usize + 1 < count => face(state, app, current + 1),
        "FontSdfToggle" => {
            if let Some(d) = state.font_import.draft.as_mut() { d.sdf.sdf_enabled = !d.sdf.sdf_enabled; }
        }
        "FontSdfSizeDecBtn" => {
            if let Some(d) = state.font_import.draft.as_mut() {
                d.sdf.sdf_glyph_size = d.sdf.effective_sdf_glyph_size().saturating_sub(8).max(me_asset::font::MIN_SDF_GLYPH_SIZE);
            }
        }
        "FontSdfSizeIncBtn" => {
            if let Some(d) = state.font_import.draft.as_mut() {
                d.sdf.sdf_glyph_size = d.sdf.effective_sdf_glyph_size().saturating_add(8).min(me_asset::font::MAX_SDF_GLYPH_SIZE);
            }
        }
        "FontSdfSpreadDecBtn" => {
            if let Some(d) = state.font_import.draft.as_mut() {
                d.sdf.sdf_spread = d.sdf.effective_sdf_spread().saturating_sub(1).max(me_asset::font::MIN_SDF_SPREAD);
            }
        }
        "FontSdfSpreadIncBtn" => {
            if let Some(d) = state.font_import.draft.as_mut() {
                d.sdf.sdf_spread = d.sdf.effective_sdf_spread().saturating_add(1).min(me_asset::font::MAX_SDF_SPREAD);
            }
        }
        SPECIMEN => { state.focus_panel = FocusPanel::Project; state.focused_input = FocusedInput::None; state.font_import.preview_focus = true; }
        "FontSpecimenResetBtn" => { state.font_import.specimen = SAMPLE.into(); }
        "FontSpecimenWrapToggle" => state.font_import.wrap = !state.font_import.wrap,
        "FontSpecimenSize14Btn" => state.font_import.size = 14.0,
        "FontSpecimenSize20Btn" => state.font_import.size = 20.0,
        "FontSpecimenSize32Btn" => state.font_import.size = 32.0,
        _ => {
            let Some(index) = id.strip_prefix("FontImportFace_").and_then(|index| index.parse::<u32>().ok()) else { return false; };
            if (index as usize) < count { face(state, app, index); }
            state.close_menus();
        }
    }
    true
}

pub(crate) fn editing_text(state: &EditorState) -> bool {
    state.font_import.preview_focus && state.active_modal == ActiveModal::None
        && matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets)
        && state.font_import.draft.as_ref().is_some_and(|draft| state.selected_asset.as_ref() == Some(&draft.path))
}

pub(crate) fn text(state: &mut EditorState, value: &str) -> bool {
    if !editing_text(state) { return false; }
    let import = &mut state.font_import;
    import.rendered_metrics = None;
    if std::mem::take(&mut import.replace_text) { import.specimen.clear(); }
    let available = 256usize.saturating_sub(import.specimen.chars().count());
    import.specimen.extend(value.chars().filter(|ch| !ch.is_control()).take(available));
    true
}

pub(crate) fn key(state: &mut EditorState, code: Option<KeyCode>, value: Option<&str>, ctrl: bool) -> bool {
    if code == Some(KeyCode::Escape) && state.font_import.pending.take().is_some() {
        state.font_ui.focus = Some(FACE_PICK.into());
        return true;
    }
    if !editing_text(state) { return false; }
    match code {
        Some(KeyCode::Escape | KeyCode::Enter) => { state.font_import.preview_focus = false; state.ime_preedit.clear(); }
        Some(KeyCode::Tab) => { state.font_import.preview_focus = false; return false; }
        Some(KeyCode::KeyA) if ctrl => state.font_import.replace_text = true,
        Some(KeyCode::Backspace) => {
            state.font_import.rendered_metrics = None;
            if std::mem::take(&mut state.font_import.replace_text) { state.font_import.specimen.clear(); }
            else { state.font_import.specimen.pop(); }
        }
        _ => if !ctrl && let Some(value) = value { text(state, value); },
    }
    true
}
