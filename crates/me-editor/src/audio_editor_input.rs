//! Native input routing for audio fields, clip search and pointer capture.

use super::{actions, host, importer, importer_ui as ui, BusView, Owner, Source, Transport};
use crate::{controls_ctx::{find_named_rect, hover_name, region_at, resolve_hit}, keyboard::EditorKeyInput, kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiRect, UiTree};
use std::{cell::RefCell, path::{Path, PathBuf}};
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(crate) struct AudioEditorState {
    pub draft: Option<importer::AudioImportDraft>,
    pub indexed_paths: Option<std::collections::HashSet<PathBuf>>,
    pub deferred: Option<importer::Deferred>,
    pub preview_owner: Option<Owner>,
    pub preview_cursor: u64,
    pub preview_spatial: bool,
    pub asset_loop: bool,
    pub transport_error: Option<(Owner, String)>,
    pub fold_listener: bool,
    pub mixer_open: bool,
    pub profiler_open: bool,
    pub distance_adjusted: Option<(Entity, f32, f32)>,
    pub drop_feedback: Option<(String, bool)>,
    pub search: String,
    pub search_focused: bool,
    pub page: usize,
    pub number: Option<NumberDraft>,
    pub keyboard: Option<String>,
    pub(crate) scene_gizmos: super::overlay::gizmos::Interaction,
    pub focus_order: RefCell<Vec<String>>,
    focus_spans: RefCell<Vec<(String, f32, f32)>>,
    drag: Option<Drag>,
}

pub(crate) struct NumberDraft { pub id: String, pub text: String, pub(crate) rejected: bool, initial: String, replacing: bool, entity: Option<Entity> }

impl NumberDraft {
    pub(crate) fn belongs_to(&self, state: &EditorState) -> bool { self.entity.is_none() || self.entity == state.inspected_entity() }
}

enum Drag {
    Source { entity: Entity, initial: Source, id: String, rect: UiRect },
    Bus { bus: super::Bus, initial: BusView, rect: UiRect },
    Seek { owner: Owner, initial: u64, requested: Option<u64>, frames: u64, rect: UiRect },
}

pub(crate) fn leave_entity(state: &mut EditorState) {
    state.mixer_group_picker = None;
    state.mixer_group_search_focus = false;
    state.audio.keyboard = None;
    if state.audio.number.as_ref().is_some_and(|draft| draft.entity.is_some()) { state.audio.number = None; }
    if is_popup(state.open_menu) { close_popup(state); }
}

pub(crate) fn is_popup(menu: OpenMenu) -> bool { matches!(menu, OpenMenu::AudioClipPick | OpenMenu::AudioLoadTypePick | OpenMenu::AudioBusPick) }

pub(crate) fn close_popup(state: &mut EditorState) {
    state.audio.search_focused = false;
    state.close_menus();
}

pub(crate) fn index_project(state: &mut EditorState, app: &mut App) {
    state.audio.indexed_paths = host(app).map(|host| {
        host.refresh_assets(app, &state.project_root);
        host.audio_assets(app, &state.project_root).into_iter().map(|(path, _)| path).collect()
    });
}

pub(crate) fn choices(state: &EditorState, app: &App) -> Vec<(PathBuf, AssetGuid)> {
    let query = state.audio.search.trim().to_ascii_lowercase();
    let mut entries = host(app).map_or_else(Vec::new, |host| host.audio_assets(app, &state.project_root));
    entries.retain(|(path, _)| state.rel_path(path).to_ascii_lowercase().contains(&query));
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

pub(crate) fn clip_popup(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, [win_w, win_h]: [f32; 2]) {
    let Some(anchor) = find_named_rect(tree, "AudioClipPickBtn") else { return };
    let w = win_w.min(328.0);
    let entries = choices(state, app);
    let page_size = 16;
    let pages = entries.len().div_ceil(page_size).max(1);
    let page = state.audio.page.min(pages - 1);
    let height = (entries.len().saturating_sub(page * page_size).min(page_size) + 5) as f32 * 28.0 + 16.0;
    let popup = ui::column(tree, "AudioClipPopover", w, 8.0);
    let mut style = tree.get(popup).unwrap().style.clone();
    style.absolute_pos = Some([anchor.x.clamp(0.0, (win_w - w).max(0.0)), (anchor.y + anchor.height).min((win_h - height).max(0.0))]);
    style.fill_color = pk::SIDE;
    style.border_width = 1.0;
    style.border_color = pk::INPUT_BORDER;
    style.clip_children = true;
    style.popup = true;
    tree.set_style(popup, style);
    tree.add_child(root, popup);
    state.audio.focus_order.borrow_mut().clear();
    let search = kit::search_box(tree, "AudioClipSearchInput", &state.audio.search, "Search Audio Clips", state.audio.search_focused, &state.ime_preedit);
    let mut search_style = tree.get(search).unwrap().style.clone();
    search_style.width = Some(w - 16.0);
    search_style.flex_grow = 0.0;
    search_style.flex_shrink = 0.0;
    tree.set_style(search, search_style);
    tree.add_child(popup, search);
    state.audio.focus_order.borrow_mut().push("AudioClipSearchInput".into());
    for (id, label) in [("AudioClip_None", "(None)"), ("AudioClip_BuiltIn_chime", "chime · 523.25 Hz · 0.25 s"), ("AudioClip_BuiltIn_beep", "beep · 440.0 Hz · 0.15 s")] {
        ui::button(tree, state, popup, id, (id != "AudioClip_None").then_some(me_ui::icons::lucide::MUSIC), label, w - 16.0, pk::TEXT, true, false);
    }
    let sep = kit::hline(tree, "AudioClipPopover::separator");
    tree.add_child(popup, sep);
    for (index, (path, _)) in entries.iter().enumerate().skip(page * page_size).take(page_size) {
        ui::button(tree, state, popup, &format!("AudioClip_Asset_{index}"), Some(me_ui::icons::lucide::MUSIC), &state.rel_path(path), w - 16.0, pk::IC_AUDIO, true, false);
    }
    let row = kit::row(tree, "AudioClipPaging", 24.0, 4.0, [0.0; 2]);
    ui::button(tree, state, row, "AudioClipPagePrevBtn", Some(me_ui::icons::lucide::ARROW_LEFT), "", 24.0, pk::TEXT, page > 0, false);
    ui::text(tree, row, "AudioClipPageCount", &format!("{} / {pages}", page + 1), pk::TEXT, true);
    ui::button(tree, state, row, "AudioClipPageNextBtn", Some(me_ui::icons::lucide::CHEVRON_RIGHT), "", 24.0, pk::TEXT, page + 1 < pages, false);
    tree.add_child(popup, row);
}

pub(crate) fn focus_number(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.audio.number.as_ref().is_some_and(|draft| draft.id == id && draft.belongs_to(state)) { return true; }
    finish_number(state, app, false);
    let value = if let Some((host, bus)) = host(app).zip(id.strip_prefix("AudioEdit_BusGain_").and_then(actions::find_bus)) {
        format!("{:.2}", host.bus(app, bus).gain)
    } else {
        let Some(source) = actions::editable_source(state).and_then(|e| actions::source(app, e)) else { return false };
        if actions::distance_field(id) && (state.is_playing || !source.spatial) { return false; }
        match id {
            "AudioEdit_Priority" => source.priority.to_string(),
            "AudioEdit_Volume" => format!("{:.2}", source.volume),
            "AudioEdit_Pitch" => format!("{:.2}", source.pitch),
            "AudioEdit_MinDist" => format!("{:.2}", source.min),
            "AudioEdit_MaxDist" => format!("{:.2}", source.max),
            "AudioEdit_LoopStart" | "AudioEdit_LoopEnd" => source.region.unwrap_or_default()[usize::from(id.ends_with("End"))].to_string(),
            _ => return false,
        }
    };
    if !id.starts_with("AudioEdit_BusGain_") { state.focus_panel = FocusPanel::Inspector; }
    let entity = (!id.starts_with("AudioEdit_BusGain_")).then(|| state.inspected_entity()).flatten();
    state.audio.number = Some(NumberDraft { id: id.into(), text: value.clone(), rejected: false, initial: value, replacing: true, entity });
    state.audio.keyboard = Some(id.into());
    true
}

pub(crate) fn finish_number(state: &mut EditorState, app: &mut App, keep_focus: bool) {
    let Some(mut draft) = state.audio.number.take() else { return };
    state.ime_preedit.clear();
    if !draft.belongs_to(state) { return; }
    let valid = actions::valid_number(&draft.id, &draft.text);
    if draft.text != draft.initial && valid && actions::write_number(state, app, &draft.id, &draft.text) {
        if keep_focus {
            focus_number(&draft.id, state, app);
            return;
        }
        draft.initial.clone_from(&draft.text);
    }
    if keep_focus { draft.rejected = !valid; state.audio.number = Some(draft); }
}

pub(crate) fn text_input(state: &mut EditorState, text: &str) -> bool {
    if let Some(draft) = &mut state.audio.number {
        if std::mem::take(&mut draft.replacing) { draft.text.clear(); }
        draft.text.push_str(text);
        draft.rejected = false;
        return true;
    }
    if state.audio.search_focused && state.open_menu == OpenMenu::AudioClipPick {
        state.audio.search.push_str(text);
        state.audio.page = 0;
        return true;
    }
    false
}

pub(crate) fn remember_geometry(state: &EditorState, tree: &UiTree) {
    if let (Some(panel), Some(body)) = (find_named_rect(tree, "AudioImporter"), find_named_rect(tree, "AudioImporterBody")) {
        crate::panels::set_scroll_max(state, 3, (body.height - panel.height).max(0.0));
    }
    let mut spans = state.audio.focus_spans.borrow_mut();
    spans.clear();
    let Some(panel) = find_named_rect(tree, "AudioImporter").or_else(|| find_named_rect(tree, "InspectorBody")) else { return };
    for id in state.audio.focus_order.borrow().iter() {
        if let Some(rect) = find_named_rect(tree, id) {
            if !is_popup(state.open_menu) { spans.push((id.clone(), rect.y - panel.y + state.insp_scroll, panel.height - rect.height)); }
        }
    }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, [ctrl, shift, alt]: [bool; 3]) -> bool {
    let code = input.code;
    if input.pressed && code == Some(KeyCode::Escape) {
        if cancel_drag(state, app) { return true; }
        if is_popup(state.open_menu) { close_popup(state); return true; }
        if state.audio.deferred.is_some() { state.audio.deferred = None; return true; }
        if let Some(draft) = &mut state.audio.number {
            if !actions::distance_field(&draft.id) && draft.text != draft.initial { draft.text.clone_from(&draft.initial); draft.replacing = true; }
            else { state.audio.number = None; state.audio.keyboard = None; }
            state.ime_preedit.clear();
            return true;
        }
    }
    if input.pressed && code == Some(KeyCode::Tab) && !ctrl && !alt && state.focused_input == FocusedInput::None
        && (importer::active(state) || state.focus_panel == FocusPanel::Inspector && (state.audio.keyboard.is_some() || state.audio.number.is_some() || is_popup(state.open_menu)))
    {
        let order = state.audio.focus_order.borrow();
        if !order.is_empty() {
            let index = state.audio.keyboard.as_ref().and_then(|focused| order.iter().position(|id| id == focused));
            let next = match (index, shift) { (Some(i), true) => (i + order.len() - 1) % order.len(), (Some(i), false) => (i + 1) % order.len(), (None, true) => order.len() - 1, (None, false) => 0 };
            let id = order[next].clone();
            drop(order);
            finish_number(state, app, false);
            state.audio.keyboard = Some(id.clone());
            if id.starts_with("AudioEdit_") { focus_number(&id, state, app); }
            state.audio.search_focused = id == "AudioClipSearchInput";
            if let Some((_, top, window)) = state.audio.focus_spans.borrow().iter().find(|(name, _, _)| *name == id) {
                let max = state.scroll_max.get()[3].max(0.0);
                state.insp_scroll = state.insp_scroll.clamp((top - window).max(0.0).min(max), (*top).max(0.0).min(max));
            }
            return true;
        }
    }
    if input.pressed && ctrl && matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) && let Some(draft) = &mut state.audio.number {
        if draft.text != draft.initial {
            draft.text.clone_from(&draft.initial);
            draft.replacing = true;
            draft.rejected = false;
            state.ime_preedit.clear();
            return true;
        }
        finish_number(state, app, false);
    }
    if state.audio.number.is_some() || state.audio.search_focused && state.open_menu == OpenMenu::AudioClipPick {
        if !input.pressed { return true; }
        match code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter) if state.audio.number.is_some() => finish_number(state, app, true),
            Some(KeyCode::Backspace) => {
                if let Some(draft) = &mut state.audio.number {
                    if std::mem::take(&mut draft.replacing) { draft.text.clear(); } else { draft.text.pop(); }
                    draft.rejected = false;
                } else { state.audio.search.pop(); state.audio.page = 0; }
            }
            Some(KeyCode::KeyA) if ctrl => { if let Some(draft) = &mut state.audio.number { draft.replacing = true; } }
            _ if !ctrl && !alt => { if let Some(text) = input.text { text_input(state, text); } }
            _ => {}
        }
        return true;
    }
    if state.focused_input != FocusedInput::None { return false; }
    if input.pressed && ctrl && matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) && importer::history(state, shift || code == Some(KeyCode::KeyY)) { return true; }
    if input.pressed && !ctrl && !alt && matches!(code, Some(KeyCode::Enter | KeyCode::Space))
        && (importer::active(state) || state.focus_panel == FocusPanel::Inspector)
        && let Some(id) = state.audio.keyboard.clone()
    {
        return crate::control_actions::handle_unity_command(&id, state, app, None);
    }
    false
}

pub(crate) fn begin_drag(id: &str, rect: UiRect, x: f32, state: &mut EditorState, app: &mut App) -> bool {
    let Some(host) = host(app) else { return false };
    let drag = if let Some(bus) = id.strip_prefix("Slider_AudioBus_").and_then(actions::find_bus) {
        Drag::Bus { bus, initial: host.bus(app, bus), rect }
    } else if matches!(id, "Slider_AudioVol" | "Slider_AudioPitch" | "Slider_AudioPriority") {
        let Some(entity) = actions::editable_source(state) else { return false };
        let Some(initial) = host.source(app, entity) else { return false };
        Drag::Source { entity, initial, id: id.into(), rect }
    } else if matches!(id, "AudioAssetWaveBar" | "AudioSrcPreviewScrub" | "AudioRuntimeSeekSlider") {
        let (owner, frames) = if id == "AudioAssetWaveBar" {
            let Some(draft) = &state.audio.draft else { return false };
            let Ok(asset) = &draft.asset else { return false };
            if state.is_playing || !importer::active(state) { return false; }
            (Owner::Asset(draft.path.clone()), asset.clip.frames)
        } else {
            let Some(entity) = state.inspected_entity() else { return false };
            let Some(src) = host.source(app, entity) else { return false };
            (if state.is_playing { Owner::Runtime(entity) } else { Owner::Source(entity) }, actions::clip_view(app, state, &src.clip).frames)
        };
        let voice = importer::voice(state, app, &owner);
        if frames == 0 || matches!(owner, Owner::Runtime(_)) && voice.playback == super::Playback::Stopped { return false; }
        Drag::Seek { owner, initial: voice.frame, requested: None, frames, rect }
    } else { return false };
    if !importer::active(state) && !id.starts_with("Slider_AudioBus_") { state.focus_panel = FocusPanel::Inspector; }
    state.audio.keyboard = Some(id.into());
    state.audio.drag = Some(drag);
    update_drag(state, app, x)
}

pub(crate) fn update_drag(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    let Some(mut drag) = state.audio.drag.take() else { return false };
    let Some(host) = host(app) else { return true };
    let fraction = |rect: &UiRect| ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
    match &mut drag {
        Drag::Bus { bus, rect, .. } => {
            let mut view = host.bus(app, *bus);
            view.gain = fraction(rect) * 2.0;
            host.set_bus(app, *bus, view);
        }
        Drag::Seek { owner, requested, frames, rect, .. } => {
            let frame = (f64::from(fraction(rect)) * *frames as f64).round() as u64;
            if *requested != Some(frame) {
                importer::transport(state, app, owner.clone(), Transport::Seek(frame));
                *requested = Some(frame);
            }
        }
        Drag::Source { entity, id, rect, initial } => {
            if actions::editable_source(state) != Some(*entity) {
                actions::finish_source_drag(state, app, *entity, initial.clone(), true);
                return true;
            }
            if let Some(mut draft) = host.source(app, *entity) {
                let t = fraction(rect);
                match id.as_str() {
                    "Slider_AudioPriority" => draft.priority = (t * 255.0).round() as u8,
                    "Slider_AudioVol" => draft.volume = t * 2.0,
                    _ => draft.pitch = 0.25 + t * 2.75,
                }
                host.live_source(app, *entity, draft);
                if state.audio.preview_owner == Some(Owner::Source(*entity)) {
                    super::production::sync_source_preview(app, *entity, state.audio.preview_spatial);
                }
            }
        }
    }
    state.audio.drag = Some(drag);
    true
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    if !update_drag(state, app, x) { return false; }
    if let Some(Drag::Source { entity, initial, .. }) = state.audio.drag.take() { actions::finish_source_drag(state, app, entity, initial, false); }
    true
}

pub(crate) fn cancel_drag(state: &mut EditorState, app: &mut App) -> bool {
    let Some(drag) = state.audio.drag.take() else { return false };
    match drag {
        Drag::Source { entity, initial, .. } => actions::finish_source_drag(state, app, entity, initial, true),
        Drag::Bus { bus, initial, .. } => { if let Some(host) = host(app) { host.set_bus(app, bus, initial); } }
        Drag::Seek { owner, initial, .. } => importer::transport(state, app, owner, Transport::Seek(initial)),
    }
    true
}

pub(crate) fn target(tree: &UiTree, point: [f32; 2], state: &EditorState) -> Option<(String, Option<Entity>)> {
    let hit = hover_name(tree, point[0], point[1]);
    if hit == "AudioClipPickBtn" {
        state.inspected_entity().map(|e| (hit, Some(e)))
    } else if hit == "scene_view" {
        Some((hit, None))
    } else if region_at(tree, point[0], point[1], &["HierarchyBody", "HierarchySection"]).is_some() {
        let item = tree.iter().find(|(_, node)| node.name.starts_with("EntityRow_") && node.computed_rect.contains(point[0], point[1]));
        if let Some((_, node)) = item && let Ok(bits) = node.name["EntityRow_".len()..].parse() {
            Some((node.name.clone(), Some(Entity::from_bits(bits))))
        } else { Some(("HierarchyBody".into(), None)) }
    } else { None }
}

pub(crate) fn hover_drop(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &App, path: &Path) {
    state.audio.drop_feedback = target(tree, point, state).map(|(id, entity)| {
        let allowed = if id == "AudioClipPickBtn" && state.inspected_entities().len() > 1 { actions::shared_sources(state, app) } else { actions::can_drop(state, app, entity) };
        let valid = super::is_audio(path) && allowed && host(app).is_some_and(|host| host.asset(app, &state.project_root, path).is_ok());
        (id, valid)
    });
}

pub(crate) fn drop_asset(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    let Some((id, target)) = target(tree, point, state) else { return false };
    if id == "AudioClipPickBtn" && state.inspected_entities().len() > 1 { return actions::drop_shared_clip(state, app, path); }
    let pos = if id == "scene_view" {
        if state.scene_is_2d { find_named_rect(tree, "scene_view").map(|rect| crate::rect_tool::world_at(state, point, rect).to_array()).unwrap_or_default() }
        else { state.cam_target.to_array() }
    } else { [0.0; 3] };
    actions::drop_audio_asset(state, app, actions::DropAudioAsset { path, entity: target, position: pos })
}

pub(crate) fn mouse_press(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App) -> bool {
    let hit = tree.hit_test(point[0], point[1]).and_then(|id| resolve_hit(tree, id));
    let Some((id, rect)) = hit else { finish_number(state, app, false); return false; };
    if !id.starts_with("AudioEdit_") { finish_number(state, app, false); }
    if let Some(node) = tree.iter().find(|(_, node)| node.name == id).map(|(_, node)| node)
        && matches!(node.kind, me_ui::WidgetKind::Panel) && (id.starts_with("Audio") || id.starts_with("Slider_Audio")) { return true; }
    if is_popup(state.open_menu) && !id.starts_with("Audio") && !id.starts_with("Slider_Audio") { close_popup(state); }
    if id.starts_with("AudioEdit_") { return focus_number(&id, state, app); }
    if begin_drag(&id, rect, point[0], state, app) { return true; }
    state.audio.keyboard = state.audio.focus_order.borrow().iter().find(|stop| stop.as_str() == id).cloned();
    false
}

#[derive(Clone, Debug)]
pub(crate) struct AssetPointer {
    path: PathBuf,
    start: [f32; 2],
    double: bool,
    moved: bool,
    owners: std::sync::Arc<[Entity]>,
    revision: u64,
}

impl AssetPointer {
    pub(crate) fn new(state: &EditorState, path: PathBuf, start: [f32; 2], double: bool) -> Self {
        Self { path, start, double, moved: false, owners: state.inspected_entities().into(), revision: state.asset_index_revision }
    }

    fn dragged(&self, [x, y]: [f32; 2]) -> bool { self.moved || (x - self.start[0]).hypot(y - self.start[1]) >= 5.0 }

    fn valid(&self, state: &EditorState, app: &App, id: &str) -> bool {
        self.revision == state.asset_index_revision && (id != "AudioClipPickBtn" || self.owners.as_ref() == state.inspected_entities()
            && self.owners.iter().all(|&e| app.world.get::<me_audio::AudioSource>(e).is_some()))
    }

    pub(crate) fn motion(&mut self, tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState, app: &App) {
        self.moved = self.dragged(point);
        let Some(tree) = tree.filter(|_| self.moved) else { state.audio.drop_feedback = None; return; };
        hover_drop(tree, point, state, app, &self.path);
        if let Some((id, true)) = &state.audio.drop_feedback && !self.valid(state, app, id) { state.audio.drop_feedback = Some((id.clone(), false)); }
    }

    pub(crate) fn finish(self, tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
        state.audio.drop_feedback = None;
        let hit = hover_name(tree, point[0], point[1]);
        if !self.valid(state, app, &hit) || !self.path.is_file() {
            state.status_message = "Audio drop cancelled because the selection or Project contents changed".into();
        } else if self.dragged(point) {
            drop_asset(tree, point, state, app, &self.path);
        } else if crate::canvas_ops::project_drag_asset(state, &hit).is_some_and(|asset| asset.path == self.path) {
            state.focus_panel = FocusPanel::Project;
            crate::control_actions::click_asset(state, self.path, false, self.double, app, renderer);
        }
    }
}
