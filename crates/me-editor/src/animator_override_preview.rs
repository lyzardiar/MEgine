//! Isolated fixed-step preview and published Animator layer readouts.
use crate::{inspector_anim2d as authoring, kit, state::{EditorState, FocusedInput}, theme_ext::pk};
use me_anim::anim2d::ControllerRef;
use me_app::{App, Time};
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationPose2D, AnimationRuntime2D, AnimatorFixedFrame2D, BlendTreeFault2D};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::HashMap;

pub(crate) const START: &str = "AnimOverridePreviewStart";
pub(crate) const WEIGHT: &str = "AnimOverridePreviewWeight";
pub(crate) const TOGGLE: &str = "AnimOverridePreviewToggle";
pub(crate) const STEP: &str = "AnimOverridePreviewStep";
pub(crate) const RESTART: &str = "AnimOverridePreviewRestart";
pub(crate) const EXIT: &str = "AnimOverridePreviewExit";

#[derive(Default)]
pub(crate) struct Session {
    active: Option<Preview>,
    suspended: Option<Preview>,
    error: Option<String>,
}

struct Preview {
    app: App,
    controller: ControllerRef,
    source: Entity,
    owner: Entity,
    author_to_sandbox: HashMap<u64, Entity>,
    trial_weight: f32,
    playing: bool,
    asset_revision: u64,
    diagnostic: Option<String>,
}

fn binding<'a>(state: &EditorState, app: &'a App) -> Option<(Entity, &'a ControllerRef)> {
    let owner = state.inspected_entity()?;
    let player = app.world.get::<AnimationPlayer2D>(owner)?;
    if !player.enabled || !EditorState::is_entity_active(app, owner) { return None; }
    let AnimationDriver2D::Animator(reference) = &player.driver else { return None; };
    (state.animator2d.active.as_ref() == Some(reference)).then_some((owner, reference))
}

fn start(state: &EditorState, author: &mut App, trial_weight: Option<f32>) -> Result<Preview, String> {
    let (source, controller) = binding(state, author).ok_or("Bind a 2D player to preview.")?;
    let controller = controller.clone();
    let mut document = authoring::controller(state, author).ok_or("Animator Controller is unavailable.")?.clone();
    let layer = document.override_layer_2d.as_mut().ok_or("Override Layer is unavailable.")?;
    let trial_weight = trial_weight.unwrap_or(layer.weight);
    layer.weight = trial_weight;

    let snapshot = me_scene::capture_scene_snapshot(&mut author.world, "Animator Layers Preview");
    let mut app = App::new();
    app.add_plugin(me_app::CorePlugin).add_plugin(AnimationPlugin2D);
    if let Some(time) = author.world.get_resource::<Time>() {
        app.world.insert_resource(Time { fixed_dt: time.fixed_dt, max_fixed_substeps: time.max_fixed_substeps, ..Time::default() });
    }
    let author_to_sandbox = me_scene::format::try_restore_scene_snapshot(&mut app.world, &snapshot).map_err(|error| error.to_string())?;
    let owner = *author_to_sandbox.get(&source.to_bits()).ok_or("Animator preview player is missing from the Scene.")?;
    let players: Vec<_> = app.world.query_filtered::<Entity, me_ecs::bevy_ecs::prelude::With<AnimationPlayer2D>>().iter(&app.world).collect();
    for player in players {
        if player != owner { app.world.entity_mut(player).remove::<AnimationPlayer2D>(); }
    }
    if let Some(mut player) = app.world.get_mut::<AnimationPlayer2D>(owner) { player.play_on_awake = true; }
    me_render::SpriteRigAssets2D::sync(&mut app.world, &state.project_root);
    me_scene::sprite_parts_2d::SpritePartRuntime2D::load_preview(&mut app.world, &author.world);
    let mut assets = AnimationAssets2D::load_with_controller_override(&mut app.world, &state.project_root, controller.guid, &document)?;
    let mut sprites = me_render::sprite_assets::SpriteAssets::open(&state.project_root)?;
    assets.validate_sprites(&mut sprites);
    let diagnostic = assets.validate_override_layer(controller.guid, &document).err();
    AnimationRuntime2D::begin(&mut app.world, assets);
    Ok(Preview { app, controller, source, owner, author_to_sandbox, trial_weight, playing: false, asset_revision: state.asset_index_revision, diagnostic })
}

pub(crate) fn cancel_draft(state: &mut EditorState) -> bool {
    if state.numeric_field.as_deref() != Some(WEIGHT) { return false; }
    state.animator2d.preview.error = None;
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    true
}

pub(crate) fn invalidate(state: &mut EditorState) {
    cancel_draft(state);
    state.animator2d.preview.active = None;
    state.animator2d.preview.error = None;
}

pub(crate) fn sync(state: &mut EditorState, app: &App) {
    if state.animator2d.preview.active.as_ref().is_some_and(|preview| {
        binding(state, app) != Some((preview.source, &preview.controller)) || state.asset_index_revision != preview.asset_revision
    }) { invalidate(state); }
}

pub(crate) fn suspend(state: &mut EditorState) {
    cancel_draft(state);
    let session = &mut state.animator2d.preview;
    session.suspended = session.active.take();
}

pub(crate) fn resume(state: &mut EditorState, app: &App, ids: &HashMap<u64, Entity>) {
    let Some(mut preview) = state.animator2d.preview.suspended.take() else { return; };
    let Some(&source) = ids.get(&preview.source.to_bits()) else { return; };
    if binding(state, app) != Some((source, &preview.controller)) || state.asset_index_revision != preview.asset_revision { return; }
    preview.source = source;
    preview.author_to_sandbox = preview.author_to_sandbox.into_iter()
        .filter_map(|(before, sandbox)| ids.get(&before).map(|author| (author.to_bits(), sandbox))).collect();
    state.animator2d.preview.active = Some(preview);
}

pub(crate) fn advance(state: &mut EditorState, dt: f32) {
    if state.is_playing { return; }
    if let Some(preview) = state.animator2d.preview.active.as_mut().filter(|preview| preview.playing) { preview.app.tick(dt); }
}

pub(crate) fn pose(state: &EditorState) -> Option<(&AnimationPose2D, &HashMap<u64, Entity>)> {
    if state.is_playing { return None; }
    let preview = state.animator2d.preview.active.as_ref()?;
    let runtime = preview.app.world.get_resource::<AnimationRuntime2D>()?;
    Some((runtime.pose(), &preview.author_to_sandbox))
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn dispatched_events(state: &EditorState) -> Option<u64> {
    let preview = state.animator2d.preview.active.as_ref()?;
    Some(preview.app.world.get_resource::<AnimationRuntime2D>()?.event_summary().dispatched)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, START | WEIGHT | TOGGLE | STEP | RESTART | EXIT) { return false; }
    if state.is_playing { return true; }
    if matches!(name, START | RESTART) {
        let trial = (name == RESTART).then(|| state.animator2d.preview.active.as_ref().map(|preview| preview.trial_weight)).flatten();
        match start(state, app, trial) {
            Ok(preview) => {
                invalidate(state);
                state.animator2d.preview.active = Some(preview);
                authoring::blend::set_focus(state, if name == START { WEIGHT } else { RESTART });
            }
            Err(error) => state.animator2d.preview.error = Some(error),
        }
    } else if name == EXIT {
        invalidate(state);
        authoring::blend::set_focus(state, START);
    } else if let Some(preview) = state.animator2d.preview.active.as_mut() {
        match name {
            WEIGHT => if state.numeric_field.as_deref() != Some(WEIGHT) {
                let value = format!("{:?}", preview.trial_weight);
                state.animator2d.preview.error = None;
                crate::timeline_2d_actions::focus_field(state, WEIGHT, value);
            },
            TOGGLE => preview.playing = !preview.playing,
            STEP => { preview.app.tick_fixed_once(); preview.playing = false; }
            _ => {}
        }
        authoring::blend::set_focus(state, name);
    }
    true
}

pub(crate) fn field(name: &str, text: &str, state: &mut EditorState, _app: &mut App) -> bool {
    if name != WEIGHT { return false; }
    if state.is_playing { return true; }
    let Some(preview) = state.animator2d.preview.active.as_mut() else { return true; };
    let error = match crate::animator_override_layers::parse_weight(text) {
        Ok(weight) => {
            preview.trial_weight = weight;
            preview.app.world.resource_mut::<AnimationRuntime2D>().set_override_weight(preview.owner, weight);
            None
        }
        Err(error) => Some(error),
    };
    state.animator2d.preview.error = error.map(str::to_owned);
    if error.is_some() {
        state.numeric_field = Some(WEIGHT.into());
        state.focused_input = FocusedInput::InspectorCanvas;
    }
    true
}

pub(crate) fn sidebar(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    if state.is_playing {
        label(tree, parent, "AnimOverrideReadoutMode", "Live Link", pk::INFO, width);
        if let Some(owner) = state.inspected_entity()
            && let Some(AnimationPlayer2D { driver: AnimationDriver2D::Animator(controller), .. }) = app.world.get::<AnimationPlayer2D>(owner)
            && let Some(runtime) = app.world.get_resource::<AnimationRuntime2D>() {
            readout(tree, parent, runtime, owner, controller.guid, width, true);
        } else { label(tree, parent, "AnimOverridePreviewUnbound", "Bind a 2D player to preview.", pk::MUTED, width); }
        return;
    }
    if !authoring::controller(state, app).is_some_and(|controller| controller.override_layer_2d.is_some()) { return; }
    let session = &state.animator2d.preview;
    if let Some(preview) = session.active.as_ref() {
        label(tree, parent, "AnimOverrideReadoutMode", "Preview", pk::INFO, width);
        let row = kit::row(tree, "AnimOverridePreviewWeightRow", 20.0, 4.0, [0.0; 2]);
        let field_width = (width - 92.0).clamp(58.0, 92.0);
        label(tree, row, "AnimOverridePreviewWeightLabel", "Preview Weight", pk::TEXT, width - field_width - 4.0);
        authoring::field(tree, state, row, WEIGHT, field_width, &format!("{:?}", preview.trial_weight));
        tree.add_child(parent, row);
        if state.numeric_field.as_deref() == Some(WEIGHT) && let Some(error) = &session.error {
            label(tree, parent, "AnimOverridePreviewWeightError", error, pk::ERR, width);
        }
        button(tree, state, parent, TOGGLE, if preview.playing { "Pause Preview" } else { "Play Preview" }, width);
        button(tree, state, parent, STEP, "Step", width);
        button(tree, state, parent, RESTART, "Restart", width);
        button(tree, state, parent, EXIT, "Exit Preview", width);
        if let Some(runtime) = preview.app.world.get_resource::<AnimationRuntime2D>() {
            if runtime.override_fixed_frame(preview.owner).is_some_and(|frame| frame.weight != preview.trial_weight) {
                label(tree, parent, "AnimOverridePreviewWeightPending", "Preview Weight pending next step", pk::MUTED, width);
            }
            readout(tree, parent, runtime, preview.owner, preview.controller.guid, width, false);
        }
        if let Some(error) = &preview.diagnostic { label(tree, parent, "AnimOverridePreviewDiagnostic", error, pk::ERR, width); }
    } else if binding(state, app).is_some() {
        button(tree, state, parent, START, "Preview Layers", width);
        if let Some(error) = &session.error { label(tree, parent, "AnimOverridePreviewDiagnostic", error, pk::ERR, width); }
    } else { label(tree, parent, "AnimOverridePreviewUnbound", "Bind a 2D player to preview.", pk::MUTED, width); }
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, width: f32) {
    let node = authoring::button(tree, state, parent, id, text, pk::TEXT);
    let mut style = tree.get(node).unwrap().style.clone();
    style.width = Some(width);
    style.clip_children = true;
    tree.set_style(node, style);
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) {
    let height = kit::wrapped_text_height(text, 11.0, FontKind::Sans, width.max(20.0)).ceil().max(16.0);
    let node = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.0 }, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, text_color: color, text_align: TextAlign::Left, clip_children: true, ..Default::default()
    });
    tree.get_mut(node).unwrap().accessible_label = Some(text.into());
    tree.add_child(parent, node);
}

fn readout(tree: &mut UiTree, parent: UiNodeId, runtime: &AnimationRuntime2D, owner: Entity, guid: me_base::AssetGuid, width: f32, live: bool) {
    let overlay = runtime.override_fixed_frame(owner);
    if let Some(overlay) = overlay {
        label(tree, parent, "AnimOverrideAppliedWeight", &format!("Applied Weight {:?} · F{}", overlay.weight, overlay.step), pk::INFO, width);
        if live && overlay.weight == 0.0 { label(tree, parent, "AnimOverrideMuted", "Muted at weight 0", pk::MUTED, width); }
    }
    if let Some(base) = runtime.animator_fixed_frame(owner) { frame_readout(tree, parent, "AnimOverrideBaseFrame", "Base Layer", base, width); }
    if let Some(overlay) = overlay { frame_readout(tree, parent, "AnimOverrideOverlayFrame", "Override Layer", &overlay.frame, width); }
    if live {
        for (index, fault) in runtime.blend_tree_diagnostics().iter().filter(|fault| fault.player == owner
            && matches!(fault.kind, BlendTreeFault2D::InvalidOverrideLayer | BlendTreeFault2D::InvalidOverrideWeight)).enumerate() {
            label(tree, parent, &format!("AnimOverrideRuntimeFault_{index}"), &fault.detail, pk::ERR, width);
        }
    }
    for (index, fault) in runtime.pose().diagnostics().iter().filter(|fault| fault.key.player == owner).enumerate() {
        let text = format!("Controller {guid} · {:?} · slot {:?} · {}", fault.key.property, fault.key.slot, fault.detail);
        label(tree, parent, &format!("AnimOverridePoseFault_{index}"), &text, pk::ERR, width);
    }
}

fn frame_readout(tree: &mut UiTree, parent: UiNodeId, id: &str, layer: &str, frame: &AnimatorFixedFrame2D, width: f32) {
    let state = if frame.state.is_empty() { "No default state" } else { &frame.state };
    let mut text = format!("{layer} · {state}");
    if let Some(tick) = frame.raw_tick { text.push_str(&format!(" · tick {tick:.4}")); }
    if let Some(progress) = frame.transition.weight() { text.push_str(&format!(" · Transition {:.1}%", progress * 100.0)); }
    label(tree, parent, id, &text, pk::TEXT, width);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::controller::OverrideLayer2D;
    use me_render::SpriteRenderer;
    use me_scene::RectTransform;
    use std::path::PathBuf;

    #[test]
    fn override_preview_weight_restart_step_and_live_link_keep_authoring_isolated() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scene = me_scene::load_scene_ron(&root.join("assets/sprite-canvas-animation/scenes/Animator.mscene.ron")).unwrap();
        let mut app = App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(AnimationPlugin2D);
        let ids = me_scene::format::try_restore_scene_snapshot(&mut app.world, &scene).unwrap();
        let (owner, sprite, panel) = (ids[&2], ids[&3], ids[&11]);
        app.world.get_mut::<RectTransform>(panel).unwrap().anchored_position[0] = 20.0;
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        state.refresh_assets();
        state.selected = Some(owner);
        authoring::sync_controller(&mut state, &app);
        authoring::edit_controller(&mut state, &mut app, |_, document| {
            let overlay = document.states[0].clone();
            document.default_state = document.states[1].name.clone();
            document.transitions.clear();
            document.override_layer_2d = Some(OverrideLayer2D { weight: 0.25, default_state: overlay.name.clone(), states: vec![overlay], transitions: vec![] });
        }).unwrap();
        let other_path = "assets/animator-blend-2d/Animations/BlendDual.controller.ron";
        let other_meta = me_asset::AssetMeta::read(&root.join(other_path), other_path, me_asset::ImporterKind::AnimatorController).unwrap();
        let mut player = AnimationPlayer2D::default();
        player.driver = AnimationDriver2D::Animator(ControllerRef { path: other_path.into(), guid: other_meta.guid });
        player.play_on_awake = true;
        let other = app.world.spawn(player).id();
        let mut other_document = authoring::controller(&state, &app).unwrap().clone();
        other_document.override_layer_2d.as_mut().unwrap().weight = 0.75;
        state.selected = Some(other);
        authoring::sync_controller(&mut state, &app);
        authoring::edit_controller(&mut state, &mut app, |_, document| *document = other_document).unwrap();
        state.selected = Some(owner);
        authoring::sync_controller(&mut state, &app);
        let history = authoring::controller_history_lengths(&state);
        let document_dirty = authoring::controller_dirty(&state);
        let author_snapshot = me_scene::capture_scene_snapshot(&mut app.world, "Author");
        assert!(command(START, &mut state, &mut app));
        for (weight, slice, x) in [(0.0, 19, 20.0), (0.25, 19, 15.0), (0.5, 3, 10.0), (1.0, 3, 0.0)] {
            assert!(field(WEIGHT, &weight.to_string(), &mut state, &mut app));
            assert!(command(RESTART, &mut state, &mut app));
            let preview = state.animator2d.preview.active.as_ref().unwrap();
            let sandbox = &preview.app.world;
            let runtime = sandbox.resource::<AnimationRuntime2D>();
            assert_eq!(runtime.override_fixed_frame(preview.owner).unwrap().weight, weight);
            assert_eq!(runtime.override_fixed_frame(preview.owner).unwrap().step, 0);
            assert_eq!(sandbox.get::<SpriteRenderer>(preview.author_to_sandbox[&sprite.to_bits()]).unwrap().sprite_slice_id, slice);
            assert_eq!(sandbox.get::<RectTransform>(preview.author_to_sandbox[&panel.to_bits()]).unwrap().anchored_position[0], x);
            assert_eq!(runtime.event_summary().dispatched, 0);
        }
        field(WEIGHT, "0.4999", &mut state, &mut app);
        advance(&mut state, 1.0);
        let preview = state.animator2d.preview.active.as_ref().unwrap();
        assert_eq!(preview.app.world.resource::<AnimationRuntime2D>().override_fixed_frame(preview.owner).unwrap().weight, 1.0);
        command(STEP, &mut state, &mut app);
        let preview = state.animator2d.preview.active.as_ref().unwrap();
        let frame = preview.app.world.resource::<AnimationRuntime2D>().override_fixed_frame(preview.owner).unwrap();
        assert_eq!((frame.step, frame.weight, frame.frame.raw_tick), (1, 0.4999, Some(1.0)));
        assert_eq!(history, authoring::controller_history_lengths(&state));
        assert_eq!(document_dirty, authoring::controller_dirty(&state));
        assert!(!state.scene_dirty);
        assert_eq!(author_snapshot, me_scene::capture_scene_snapshot(&mut app.world, "Author"));

        suspend(&mut state);
        state.is_playing = true;
        crate::timeline_2d_actions::begin_fixed_runtime(&mut state, &mut app);
        assert!(pose(&state).is_none());
        let other_frame = app.world.resource::<AnimationRuntime2D>().override_fixed_frame(other).unwrap();
        assert_eq!((other_frame.step, other_frame.weight), (0, 0.75));
        app.world.resource_mut::<AnimationRuntime2D>().set_override_weight(owner, 1.0);
        AnimationRuntime2D::refresh(&mut app.world);
        AnimationRuntime2D::refresh(&mut app.world);
        let mut tree = UiTree::new();
        let parent = kit::grow_col(&mut tree, "Layers", pk::INPUT);
        sidebar(&mut tree, &app, &state, parent, 180.0);
        let applied = tree.iter().find(|(_, node)| node.name == "AnimOverrideAppliedWeight").unwrap().1;
        assert_eq!(applied.accessible_label.as_deref(), Some("Applied Weight 0.25 · F0"));
        app.tick_fixed_once();
        let frame = app.world.resource::<AnimationRuntime2D>().override_fixed_frame(owner).unwrap();
        assert_eq!((frame.step, frame.weight), (1, 1.0));
        AnimationRuntime2D::stop(&mut app.world);
        invalidate(&mut state);
        state.is_playing = false;
        let restored_ids = ids.values().copied().chain([other]).map(|entity| (entity.to_bits(), entity)).collect();
        resume(&mut state, &app, &restored_ids);
        assert!(pose(&state).is_some());
        let preview = state.animator2d.preview.active.as_ref().unwrap();
        let frame = preview.app.world.resource::<AnimationRuntime2D>().override_fixed_frame(preview.owner).unwrap();
        assert_eq!((frame.step, frame.weight), (1, 0.4999));
        assert_eq!(authoring::controller(&state, &app).unwrap().override_layer_2d.as_ref().unwrap().weight, 0.25);
        command(EXIT, &mut state, &mut app);
        assert!(pose(&state).is_none());
        assert_eq!(author_snapshot, me_scene::capture_scene_snapshot(&mut app.world, "Author"));
    }
}
