//! Native input routing for audio fields, clip search and pointer capture.

use super::{actions, host, importer, BusView, Owner, Source, Transport};
use crate::{controls_ctx::{find_named_rect, hover_name, region_at, resolve_hit}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_ecs::Entity;
use me_ui::{UiRect, UiTree};
use std::{cell::RefCell, path::{Path, PathBuf}};
use winit::keyboard::KeyCode;

#[path = "audio_editor_input/drop.rs"]
pub(super) mod drop;

#[derive(Default)]
pub(crate) struct AudioEditorState {
    pub draft: Option<importer::AudioImportDraft>,
    pub(crate) inspection: super::inspection::Loader,
    pub indexed_paths: Option<std::collections::HashSet<PathBuf>>,
    pub deferred: Option<importer::Deferred>,
    pub(crate) scene_replacement_confirmed: bool,
    pub preview_owner: Option<Owner>,
    pub preview_cursor: u64,
    pub preview_spatial: bool,
    pub asset_loop: bool,
    pub transport_error: Option<(Owner, String)>,
    pub fold_listener: bool,
    pub mixer_open: bool,
    pub profiler_open: bool,
    pub copied_source: Option<me_scene::SerializedAudioSource>,
    pub distance_adjusted: Option<(Entity, f32, f32)>,
    pub drop_feedback: Option<(String, bool)>,
    drop_probe: Option<drop::Probe>,
    pub(super) clip_picker: super::picker::Picker,
    pub(crate) output_picker_targets: Vec<Entity>,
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

pub(crate) struct NumberDraft { pub id: String, pub text: String, pub(crate) rejected: bool, initial: String, base: Option<f32>, replacing: bool, entity: Option<Entity> }

impl NumberDraft {
    pub(crate) fn belongs_to(&self, state: &EditorState) -> bool { self.entity.is_none() || self.entity == state.inspected_entity() }

    fn relative(&self) -> Option<f32> {
        let value = crate::inspector_actions::resolve_number(&self.text, self.base?)?;
        (self.id != "AudioEdit_Priority" || value.fract() == 0.0).then_some(value)
    }

    pub(crate) fn valid(&self) -> bool {
        if self.text.contains('=') { self.relative().is_some() } else { actions::valid_number(&self.id, &self.text) }
    }
}

enum Drag {
    Source { entity: Entity, initial: Source, id: String, rect: UiRect },
    Bus { bus: super::Bus, initial: BusView, rect: UiRect },
    Seek { owner: Owner, initial: u64, requested: Option<u64>, frames: u64, rect: UiRect },
}

pub(crate) fn leave_entity(state: &mut EditorState) {
    state.mixer_group_picker = None;
    state.audio.output_picker_targets.clear();
    state.mixer_group_search_focus = false;
    state.audio.keyboard = None;
    if state.audio.number.as_ref().is_some_and(|draft| draft.entity.is_some()) { state.audio.number = None; }
    if is_popup(state.open_menu) { close_popup(state); }
}

pub(crate) fn is_popup(menu: OpenMenu) -> bool { matches!(menu, OpenMenu::AudioClipPick | OpenMenu::AudioLoadTypePick | OpenMenu::AudioBusPick) }

pub(crate) fn close_popup(state: &mut EditorState) {
    state.close_menus();
}

pub(crate) fn index_project(state: &mut EditorState, app: &mut App) {
    state.project_results.get_mut().take();
    state.audio.indexed_paths = host(app).map(|host| {
        host.refresh_assets(app, &state.project_root);
        host.audio_assets(app, &state.project_root).into_iter().map(|(path, _)| path).collect()
    });
}

pub(crate) use super::picker::build as clip_popup;

pub(crate) fn closed_clip_picker(state: &mut EditorState) {
    if state.open_menu == OpenMenu::AudioClipPick { super::picker::close(state); }
}

pub(crate) fn focus_number(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.audio.number.as_ref().is_some_and(|draft| draft.id == id && draft.belongs_to(state)) { return true; }
    finish_number(state, app, false);
    let scalar = |v: f32| (format!("{v:.2}"), Some(v));
    let (value, base) = if let Some((host, bus)) = host(app).zip(id.strip_prefix("AudioEdit_BusGain_").and_then(actions::find_bus)) {
        scalar(host.bus(app, bus).gain)
    } else {
        let Some(source) = actions::editable_source(state).and_then(|e| actions::source(app, e)) else { return false };
        if actions::distance_field(id) && (state.is_playing || !source.spatial) { return false; }
        match id {
            "AudioEdit_Priority" => (source.priority.to_string(), Some(source.priority as f32)),
            "AudioEdit_Volume" => scalar(source.volume),
            "AudioEdit_Pitch" => scalar(source.pitch),
            "AudioEdit_MinDist" => scalar(source.min),
            "AudioEdit_MaxDist" => scalar(source.max),
            "AudioEdit_LoopStart" | "AudioEdit_LoopEnd" => (source.region.unwrap_or_default()[usize::from(id.ends_with("End"))].to_string(), None),
            _ => return false,
        }
    };
    if !id.starts_with("AudioEdit_BusGain_") { state.focus_panel = FocusPanel::Inspector; }
    let entity = (!id.starts_with("AudioEdit_BusGain_")).then(|| state.inspected_entity()).flatten();
    state.audio.number = Some(NumberDraft { id: id.into(), text: value.clone(), rejected: false, initial: value, base, replacing: true, entity });
    state.audio.keyboard = Some(id.into());
    true
}

pub(crate) fn finish_number(state: &mut EditorState, app: &mut App, keep_focus: bool) {
    let Some(mut draft) = state.audio.number.take() else { return };
    state.ime_preedit.clear();
    if !draft.belongs_to(state) { return; }
    let resolved = if draft.text.contains('=') { draft.relative().map(|v| v.to_string()) } else { None };
    let text = resolved.as_deref().unwrap_or(&draft.text);
    let valid = resolved.is_some() || actions::valid_number(&draft.id, text);
    if draft.text != draft.initial && valid && actions::write_number(state, app, &draft.id, text) {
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
        state.audio.search.extend(text.chars().filter(|ch| !ch.is_control()));
        state.audio.page = 0;
        return true;
    }
    false
}

pub(crate) fn remember_geometry(state: &EditorState, tree: &UiTree) {
    let importer = importer::has_surface(state).then(|| find_named_rect(tree, "AudioImporter")).flatten();
    if let Some(panel) = importer && let Some(body) = find_named_rect(tree, "AudioImporterBody") {
        crate::panels::set_scroll_max(state, 3, (body.height - panel.height).max(0.0));
    }
    let mut spans = state.audio.focus_spans.borrow_mut();
    spans.clear();
    let order = state.audio.focus_order.borrow();
    if order.is_empty() || is_popup(state.open_menu) { return; }
    let Some(panel) = importer.or_else(|| find_named_rect(tree, "InspectorBody")) else { return };
    for id in order.iter() {
        if let Some(rect) = find_named_rect(tree, id) {
            spans.push((id.clone(), rect.y - panel.y + state.insp_scroll, panel.height - rect.height));
        }
    }
}

pub(crate) fn claims_project_key(state: &EditorState, code: KeyCode) -> bool {
    let Some(id) = state.audio.keyboard.as_deref() else { return false; };
    importer::has_surface(state)
        && state.audio.focus_order.borrow().iter().any(|control| control == id)
        && (matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) || id == "AudioAssetWaveBar"
            && matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End))
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, [ctrl, shift, alt]: [bool; 3]) -> bool {
    if state.is_playing {
        if state.open_menu == OpenMenu::AudioLoadTypePick { close_popup(state); }
        if state.audio.keyboard.as_deref().is_some_and(|id| id.starts_with("AudioImport") || id.starts_with("AudioAssetPreview") || id == "AudioAssetWaveBar") {
            state.audio.keyboard = None;
        }
    }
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
    if super::picker::key(state, app, input, [ctrl, shift, alt]) { return true; }
    if input.pressed && code == Some(KeyCode::Tab) && !ctrl && !alt && state.focused_input == FocusedInput::None
        && (importer::has_surface(state) || state.focus_panel == FocusPanel::Inspector && (state.audio.keyboard.is_some() || state.audio.number.is_some() || is_popup(state.open_menu)))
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
    if state.audio.number.is_some() {
        if !input.pressed { return true; }
        match code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter) if state.audio.number.is_some() => finish_number(state, app, true),
            Some(KeyCode::Backspace) => {
                if let Some(draft) = &mut state.audio.number {
                    if std::mem::take(&mut draft.replacing) { draft.text.clear(); } else { draft.text.pop(); }
                    draft.rejected = false;
                }
            }
            Some(KeyCode::KeyA) if ctrl => { if let Some(draft) = &mut state.audio.number { draft.replacing = true; } }
            _ if !ctrl && !alt => { if let Some(text) = input.text { text_input(state, text); } }
            _ => {}
        }
        return true;
    }
    if state.focused_input != FocusedInput::None { return false; }
    if input.pressed && ctrl && matches!(code, Some(KeyCode::KeyZ | KeyCode::KeyY)) && importer::history(state, shift || code == Some(KeyCode::KeyY)) { return true; }
    let asset_surface = importer::has_surface(state);
    if input.pressed && !ctrl && !alt
        && (asset_surface || state.focus_panel == FocusPanel::Inspector)
        && let Some(id) = state.audio.keyboard.clone()
    {
        if asset_surface && !state.audio.focus_order.borrow().contains(&id) {
            state.audio.keyboard = None;
            return false;
        }
        if id == "AudioAssetWaveBar" {
            return wave_key(input, state, app);
        }
        if matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)) {
            return input.repeat && asset_surface
                || crate::control_actions::handle_unity_command(&id, state, app, None);
        }
    }
    false
}

fn wave_key(input: EditorKeyInput<'_>, state: &mut EditorState, app: &mut App) -> bool {
    let Some(draft) = state.audio.draft.as_ref() else { return false; };
    let Ok(asset) = &draft.asset else { return false; };
    let owner = Owner::Asset(draft.path.clone());
    let cursor = importer::voice(state, app, &owner).frame;
    let step = u64::from(asset.clip.sample_rate).max(10) / 10;
    let frame = match input.code {
        Some(KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter) => {
            if !input.repeat { importer::toggle_transport(state, app, owner); }
            return true;
        }
        Some(KeyCode::ArrowLeft) => cursor.saturating_sub(step),
        Some(KeyCode::ArrowRight) => cursor.saturating_add(step),
        Some(KeyCode::Home) => 0,
        Some(KeyCode::End) => asset.clip.frames.saturating_sub(1),
        _ => return false,
    };
    importer::transport(state, app, owner, Transport::Seek(frame));
    true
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
                    _ => draft.pitch = super::pitch_at_fraction(t),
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
        if state.inspected_entities().len() > 1 { Some((hit, None)) }
        else { state.inspected_entity().map(|e| (hit, Some(e))) }
    } else if hit == "scene_view" {
        Some((hit, None))
    } else if region_at(tree, point[0], point[1], &["HierarchyBody", "HierarchySection"]).is_some() {
        let mut node = tree.hit_test(point[0], point[1]);
        while let Some(row) = node.and_then(|id| tree.get(id)) {
            if let Some(bits) = row.name.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()) {
                return Some((row.name.clone(), Some(Entity::from_bits(bits))));
            }
            node = row.parent;
        }
        Some(("HierarchyBody".into(), None))
    } else { None }
}

fn drop_position(tree: &UiTree, state: &EditorState, point: [f32; 2], id: &str) -> Option<[f32; 3]> {
    if id != "scene_view" { return Some([0.0; 3]); }
    let rect = find_named_rect(tree, id).filter(|rect| rect.width > 0.0 && rect.height > 0.0)?;
    let world = if state.scene_is_2d {
        crate::rect_tool::world_at(state, point, rect)
    } else {
        // Keep the depth of the camera pivot while placing at the cursor.
        let ray = crate::gizmo_drag::scene_ray(state, point, rect);
        let (camera, _) = state.scene_camera_pose();
        let normal = (camera - state.cam_target).normalize_or_zero();
        me_render::ray_plane_intersect(ray, state.cam_target, normal)?
    };
    world.is_finite().then_some(world.to_array())
}

pub(crate) fn hover_drop(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &App, path: &Path) {
    state.audio.drop_feedback = target(tree, point, state).map(|(id, entity)| {
        let allowed = if id == "AudioClipPickBtn" && state.inspected_entities().len() > 1 { actions::shared_sources(state, app) } else { actions::can_drop(state, app, entity) };
        let valid = allowed
            && entity.is_none_or(|entity| app.world.get_entity(entity).is_ok())
            && drop_position(tree, state, point, &id).is_some()
            && drop::hover_asset(state, app, path);
        (id, valid)
    });
}

pub(crate) fn drop_asset(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    state.audio.drop_feedback = None;
    state.audio.drop_probe = None;
    let Some((id, target)) = target(tree, point, state) else { return false };
    if id == "AudioClipPickBtn" && state.inspected_entities().len() > 1 { return actions::drop_shared_clip(state, app, path); }
    let Some(position) = drop_position(tree, state, point, &id) else {
        state.status_message = "Cannot place an Audio Source at this Scene point".into();
        return false;
    };
    actions::drop_audio_asset(state, app, actions::DropAudioAsset { path, entity: target, position })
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
    let in_focus = state.audio.focus_order.borrow().iter().any(|stop| stop.as_str() == id);
    if in_focus {
        state.audio.keyboard = Some(id);
    } else if !id.starts_with("Audio") && !id.starts_with("Fold_Audio") {
        state.audio.keyboard = None;
    }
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

    pub(crate) fn finish(self, tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App, source: Option<&crate::asset_db::relocation::MoveSource>, renderer: Option<&mut me_render::SceneRenderer>) {
        state.audio.drop_feedback = None;
        state.audio.drop_probe = None;
        let hit = hover_name(tree, point[0], point[1]);
        if !self.valid(state, app, &hit) || !self.path.is_file() {
            state.status_message = "Audio drop cancelled because the selection or Project contents changed".into();
        } else if self.dragged(point) {
            let script_owner = (self.owners.as_ref() == state.inspected_entities()).then(|| state.inspected_entity()).flatten();
            if !crate::asset_db::relocation::drop_in_project(tree, state, app, point, &hit, &self.path, false, source)
                && !crate::inspector_panel::script_assets::drop_asset(tree, state, app, point, &self.path, script_owner)
            {
                drop_asset(tree, point, state, app, &self.path);
            }
        } else if crate::canvas_ops::project_drag_asset(state, &hit).is_some_and(|asset| asset.path == self.path) {
            state.focus_panel = FocusPanel::Project;
            crate::control_actions::click_asset(state, self.path, false, self.double, app, renderer);
        }
    }
}

#[cfg(test)]
#[test]
fn audio_geometry_preserves_importer_scroll_and_source_focus() {
    use me_ui::{UiStyle, WidgetKind};

    fn panel(tree: &mut UiTree, name: &str, y: f32, height: f32) {
        let id = tree.spawn(name, WidgetKind::Panel, UiStyle::default());
        if let Some(root) = tree.root() { tree.add_child(root, id); } else { tree.set_root(id); }
        tree.get_mut(id).unwrap().computed_rect = UiRect { x: 0.0, y, width: 200.0, height };
    }

    let mut state = EditorState::default();
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(PathBuf::from("sound.mp3"));
    let mut tree = UiTree::new();
    panel(&mut tree, "AudioImporter", 10.0, 80.0);
    panel(&mut tree, "AudioImporterBody", 10.0, 128.0);
    assert!(state.audio.focus_order.borrow().is_empty());
    remember_geometry(&state, &tree);
    assert_eq!(state.scroll_max.get()[3], 48.0);

    state.focus_panel = FocusPanel::Inspector;
    state.selected_asset = None;
    state.insp_scroll = 12.0;
    let mut tree = UiTree::new();
    panel(&mut tree, "InspectorBody", 20.0, 100.0);
    panel(&mut tree, "AudioEdit_Volume", 42.0, 18.0);
    state.audio.focus_order.borrow_mut().push("AudioEdit_Volume".into());
    remember_geometry(&state, &tree);
    assert_eq!(state.audio.focus_spans.borrow().as_slice(), &[("AudioEdit_Volume".to_owned(), 34.0, 82.0)]);

    state.audio.focus_order.borrow_mut().clear();
    remember_geometry(&state, &tree);
    assert!(state.audio.focus_spans.borrow().is_empty());
}
