//! Isolated fixed-step transport for one selected Animator transition.
use crate::{inspector_anim2d as doc, state::{EditorState, FocusPanel}, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorParamValue, AnimatorStateNode, AnimatorTransition, anim2d::{AnimationClip2D, AnimatorStepPolicy2D, ClipRef, FixedClock2D, TrackProperty2D}};
use me_app::{App, Time};
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDiagnostic2D, AnimationFrame2D, AnimationPlayer2D, AnimationRuntime2D, AnimationValue2D};
use std::collections::{HashSet, HashMap};

const LEAD: u64 = 10;
const TAIL: u64 = 10;

#[derive(Default)]
pub(crate) struct PreviewState {
    session: Option<TransitionPreviewSession2D>,
    clip_revision: Option<u64>,
    clips: HashMap<(me_base::AssetGuid, String), Option<AnimationClip2D>>,
    pub(crate) target_side: bool,
    live_parameters: Option<(Entity, Vec<me_anim::AnimatorParam>)>,
    edit_selection: Option<(AnimatorSelection, bool, f32)>,
}

struct TransitionPreviewSession2D {
    ids: HashMap<u64, Entity>,
    author_owner: Entity,
    owner: Entity,
    controller_revision: u64,
    author_history: (usize, usize),
    bindings: Vec<(u32, Option<Entity>)>,
    local: App,
    index: usize,
    trigger: u64,
    total_steps: u64,
    step: u64,
    blend_steps: u64,
    fixed_dt: f64,
    playing: bool,
    fractional_steps: f64,
    project_revision: u64,
    step_seconds: f64,
    diagnostics: Vec<AnimationDiagnostic2D>,
}

pub(crate) fn selected_transition(state: &EditorState) -> Option<usize> {
    state.animator2d.active.as_ref()?;
    let AnimatorSelection::Transition(i) = state.tools.anim_selected else { return None };
    Some(i)
}

pub(crate) fn sync_clips(state: &mut EditorState, app: &App) {
    let references: Vec<_> = doc::controller(state, app).into_iter().filter(|_| state.animator2d.active.is_some())
        .flat_map(|ctrl| ctrl.states.iter().filter_map(|node| node.motion_2d.clone())).collect();
    let cache = &mut state.animator2d.preview;
    if cache.clip_revision != Some(state.asset_index_revision) {
        cache.clip_revision = Some(state.asset_index_revision);
        cache.clips.clear();
    }
    if references.iter().all(|reference| cache.clips.contains_key(&(reference.guid, reference.path.clone()))) { return; }
    let index = me_asset::AnimationAssetIndex::scan(&state.project_root).ok();
    for reference in references {
        cache.clips.entry((reference.guid, reference.path.clone())).or_insert_with(|| {
            let path = index.as_ref()?.resolve(reference.guid, &reference.path, me_asset::ImporterKind::Animation2DClip).ok()?;
            let clip = std::fs::read_to_string(path).ok()?;
            AnimationClip2D::from_ron(&clip).ok().map(|(clip, _)| clip)
        });
    }
}

pub(crate) fn clip_ref<'a>(state: &'a EditorState, app: &'a App, reference: &ClipRef) -> Option<&'a AnimationClip2D> {
    app.world.get_resource::<AnimationRuntime2D>().and_then(|runtime| runtime.assets().clip(reference).ok())
        .or_else(|| state.anim2d.documents.get(&reference.guid).map(|doc| &doc.value))
        .or_else(|| state.animator2d.preview.clips.get(&(reference.guid, reference.path.clone()))?.as_ref())
}

pub(crate) fn clip<'a>(state: &'a EditorState, app: &'a App, node: &AnimatorStateNode) -> Option<&'a AnimationClip2D> {
    clip_ref(state, app, node.motion_2d.as_ref()?)
}

pub(crate) fn normalized(state: &EditorState, app: &App, node: &AnimatorStateNode, tick: Option<f64>) -> Option<f32> {
    Some((tick? / f64::from(clip(state, app, node)?.duration_ticks)) as f32)
}

pub(crate) fn one_sided(state: &EditorState, app: &App, ctrl: &AnimatorController, tr: &AnimatorTransition) -> Vec<(u32, TrackProperty2D, bool)> {
    let channels = |name: &str| ctrl.states.iter().find(|node| node.name == name).and_then(|node| clip(state, app, node))
        .into_iter().flat_map(|clip| &clip.tracks).map(|track| (track.slot, track.kind.property())).collect::<HashSet<_>>();
    let current_source = if tr.from_state == "Any State" {
        frame(state, app).and_then(|f| f.blend.as_ref()).and_then(|b| ctrl.states.get(b.source_state_index))
            .or_else(|| ctrl.states.iter().find(|node| node.name == ctrl.default_state && node.name != tr.to_state))
            .or_else(|| ctrl.states.iter().find(|node| node.name != tr.to_state)).map(|node| node.name.as_str())
    } else { Some(tr.from_state.as_str()) };
    let source = current_source.map_or_else(HashSet::new, channels);
    let target = channels(&tr.to_state);
    let mut channels: Vec<_> = source.symmetric_difference(&target).map(|&(slot, property)| (slot, property, source.contains(&(slot, property)))).collect();
    channels.sort_by_key(|(slot, property, _)| (*slot, TrackProperty2D::ALL.iter().position(|p| p == property)));
    channels
}

fn fixed_dt(app: &App) -> f64 {
    app.world.get_resource::<Time>().map_or(FixedClock2D::DEFAULT_DT, |time| FixedClock2D::host_fixed_dt(time.fixed_dt))
}

pub(crate) fn step_seconds(state: &EditorState, app: &App) -> f64 {
    let speed = state.inspected_entity().and_then(|e| app.world.get::<AnimationPlayer2D>(e)).map_or(1.0, |p| p.speed);
    fixed_dt(app) * if speed.is_finite() { f64::from(speed.clamp(0.0, 16.0)) } else { 0.0 }
}

fn trigger_step(tr: &AnimatorTransition, node: &AnimatorStateNode, clip: Option<&AnimationClip2D>, dt: f64) -> u64 {
    let duration = clip.map_or(f64::from(node.duration), |clip| f64::from(clip.duration_ticks) / f64::from(clip.ticks_per_second));
    let stride = dt * f64::from(node.speed.max(0.0));
    let exit = if tr.has_exit_time && stride > 0.0 && tr.exit_time.is_finite() {
        (f64::from(tr.exit_time.max(0.0)) * duration / stride - 1e-6).ceil().clamp(0.0, 36_000.0) as u64
    } else { 0 };
    exit.max(LEAD + 1)
}

pub(crate) fn source_trigger_tick(state: &EditorState, app: &App, tr: &AnimatorTransition, node: Option<&AnimatorStateNode>, clip: Option<&AnimationClip2D>) -> f64 {
    let Some((node, clip)) = node.zip(clip) else { return 0.0 };
    let dt = step_seconds(state, app);
    let mut timing = clip.timing();
    timing.wrap_mode = if node.looping { me_anim::anim2d::WrapMode2D::Loop } else { me_anim::anim2d::WrapMode2D::Once };
    timing.playback_tick(trigger_step(tr, node, Some(clip), dt) as f64 * dt * f64::from(node.speed.max(0.0)))
}

pub(crate) fn blend_steps(duration: f32, step: f64) -> u64 {
    if step <= 0.0 { return 0; }
    ((f64::from(duration) / step) * (1.0 - 1e-8)).ceil() as u64
}

fn session(state: &EditorState) -> Option<&TransitionPreviewSession2D> {
    let session = state.animator2d.preview.session.as_ref()?;
    (!state.is_playing && state.inspected_entity() == Some(session.author_owner)).then_some(session)
}

pub(crate) fn active(state: &EditorState) -> bool { session(state).is_some() }
pub(crate) fn playing(state: &EditorState) -> bool { session(state).is_some_and(|session| session.playing) }
pub(crate) fn fraction(state: &EditorState) -> f32 {
    session(state).map_or(0.0, |s| (s.step - s.trigger + LEAD) as f32 / (s.total_steps - s.trigger + LEAD) as f32)
}

pub(crate) fn exit(state: &mut EditorState) {
    if !state.is_playing { state.animator2d.preview.session = None; }
}

fn runtime<'a>(state: &'a EditorState, app: &'a App) -> Option<(&'a AnimationRuntime2D, Entity)> {
    if let Some(session) = session(state) { return Some((session.local.world.get_resource()?, session.owner)); }
    if !state.is_playing || !state.tools.anim_live_link || state.animator2d.active.is_none() { return None; }
    Some((app.world.get_resource()?, state.inspected_entity()?))
}

pub(crate) fn frame<'a>(state: &'a EditorState, app: &'a App) -> Option<&'a AnimationFrame2D> {
    let (runtime, entity) = runtime(state, app)?;
    runtime.frame(entity)
}

pub(crate) fn diagnostics<'a>(state: &'a EditorState, app: &'a App) -> &'a [AnimationDiagnostic2D] {
    if let Some(s) = session(state) { return &s.diagnostics; }
    runtime(state, app).map_or(&[], |(runtime, _)| runtime.pose().diagnostics())
}

pub(crate) fn slices(state: &EditorState, app: &App) -> Vec<(u32, u32)> {
    let Some((runtime, entity)) = runtime(state, app) else { return Vec::new() };
    runtime.pose().writes().iter().filter(|write| write.player == entity).filter_map(|write| match &write.value {
        AnimationValue2D::Sprite(sprite) => Some((write.slot, sprite.slice_id)),
        _ => None,
    }).collect()
}

pub(crate) fn queued(state: &EditorState, app: &App, ctrl: &AnimatorController) -> bool {
    frame(state, app).and_then(|frame| frame.blend.as_ref()).and_then(|b| ctrl.transitions.get(b.transition_index))
        .is_some_and(|tr| !tr.blend_2d.interruptible)
}

pub(crate) fn refresh_live_parameters(state: &mut EditorState, runtime: &mut AnimationRuntime2D) {
    let live = state.inspected_entity().and_then(|owner| runtime.animator_mut(owner).map(|ctrl| (owner, &ctrl.parameters)));
    match (live, state.animator2d.preview.live_parameters.as_mut()) {
        (Some((owner, params)), Some((cached, values))) if owner == *cached => values.clone_from(params),
        (other, _) => state.animator2d.preview.live_parameters = other.map(|(owner, values)| (owner, values.clone())),
    }
}

pub(crate) fn live_parameters(state: &EditorState, ctrl: &mut AnimatorController) {
    if let Some((_, values)) = state.animator2d.preview.live_parameters.as_ref().filter(|(owner, _)| state.inspected_entity() == Some(*owner)) {
        ctrl.parameters.clone_from(values);
    }
}

pub(crate) fn edit_live_parameter(state: &mut EditorState, app: &mut App, index: usize, edit: impl FnOnce(&mut AnimatorParamValue)) -> bool {
    if !state.is_playing || state.animator2d.active.is_none() { return false; }
    if let Some(owner) = state.inspected_entity() && let Some(mut runtime) = app.world.get_resource_mut::<AnimationRuntime2D>() {
        if let Some(param) = runtime.animator_mut(owner).and_then(|ctrl| ctrl.parameters.get_mut(index)) { edit(&mut param.value); }
        refresh_live_parameters(state, &mut runtime);
    }
    true
}

fn build_local() -> App {
    let mut local = App::new();
    local.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin)
        .add_plugin(me_scene::ScenePlugin).add_plugin(me_ui_bridge::GameUiBridgePlugin);
    local
}

fn author_history(app: &App) -> (usize, usize) {
    app.world.get_resource::<me_scene::TransactionLog>().map_or((0, 0), |log| (log.undo_len(), log.redo_len()))
}

fn bindings(app: &App, owner: Entity) -> Vec<(u32, Option<Entity>)> {
    app.world.get::<AnimationPlayer2D>(owner).into_iter().flat_map(|player| player.bindings())
        .map(|(&slot, binding)| (slot, binding.target(&app.world))).collect()
}

fn start(state: &mut EditorState, app: &mut App) -> Result<(), String> {
    let index = selected_transition(state).ok_or("Select a transition")?;
    let reference = state.animator2d.active.clone().ok_or("Select an Animator Controller")?;
    let author_owner = state.inspected_entity().ok_or("Select an Animator player")?;
    let authored = doc::controller(state, app).ok_or("Missing Animator Controller")?;
    let controller_revision = doc::revision(state);
    let mut preview_ctrl = authored.clone();
    let tr = preview_ctrl.transitions.get(index).ok_or("Missing transition")?;
    let source = if tr.from_state == "Any State" {
        preview_ctrl.states.iter().find(|node| node.name == preview_ctrl.default_state && node.name != tr.to_state)
            .or_else(|| preview_ctrl.states.iter().find(|node| node.name != tr.to_state))
    } else { preview_ctrl.states.iter().find(|node| node.name == tr.from_state) }.ok_or("Missing transition source")?;
    let step_seconds = step_seconds(state, app);
    if step_seconds <= 0.0 { return Err("Preview requires Animation Player 2D Speed above zero".into()); }
    let trigger = trigger_step(tr, source, clip(state, app, source), step_seconds);
    let blend_steps = blend_steps(tr.blend_2d.sanitized().duration_sec, step_seconds);
    let total_steps = trigger.saturating_add(blend_steps.max(1) - 1).saturating_add(TAIL);
    preview_ctrl.default_state.clone_from(&source.name);
    let dt = fixed_dt(app);
    let scene = me_scene::capture_scene_snapshot(&mut app.world, "Animator 2D Preview");
    let mut local = build_local();
    local.world.resource_mut::<Time>().fixed_dt = dt as f32;
    let ids = me_scene::restore_scene_snapshot(&mut local.world, &scene);
    let owner = *ids.get(&author_owner.to_bits()).ok_or("The Animator player is outside the scene snapshot")?;
    let mut assets = AnimationAssets2D::load_preview(&mut local.world, &state.project_root, &reference, preview_ctrl)?;
    if let Ok(mut sprites) = me_render::sprite_assets::SpriteAssets::open(&state.project_root) { assets.validate_sprites(&mut sprites); }
    AnimationRuntime2D::begin(&mut local.world, assets);
    AnimationRuntime2D::play(&mut local.world, owner);
    let s = TransitionPreviewSession2D { ids, author_owner, owner, controller_revision, author_history: author_history(app), bindings: bindings(app, author_owner), local, index, trigger,
        total_steps, step: 0, blend_steps, fixed_dt: dt, playing: false, fractional_steps: 0.0, project_revision: state.asset_index_revision, step_seconds, diagnostics: Vec::new() };
    state.anim2d.exit_preview();
    state.animator2d.preview.session = Some(s);
    seek(state, app, trigger - LEAD);
    Ok(())
}

fn ensure(state: &mut EditorState, app: &mut App) -> bool {
    if active(state) { return true; }
    if let Err(error) = start(state, app) { state.log("WARN", format!("Animator 2D preview: {error}")); return false; }
    true
}

fn seek(state: &mut EditorState, app: &mut App, step: u64) {
    let Some(old) = session(state) else { return };
    if step < old.step && let Err(error) = start(state, app) {
        exit(state);
        state.log("WARN", format!("Animator 2D preview: {error}"));
        return;
    }
    let Some(s) = state.animator2d.preview.session.as_mut() else { return };
    let step = step.clamp(s.trigger - LEAD, s.total_steps);
    while s.step < step {
        s.step += 1;
        let policy = if s.step == s.trigger { AnimatorStepPolicy2D::Force(s.index) } else { AnimatorStepPolicy2D::Suppress };
        AnimationRuntime2D::preview_step(&mut s.local.world, s.owner, policy);
    }
    s.diagnostics = s.local.world.resource::<AnimationRuntime2D>().pose().diagnostics().iter().filter_map(|diag| {
        let mut diag = diag.clone();
        let remap = |entity: Entity| s.ids.iter().find(|(_, local)| **local == entity).map(|(&id, _)| Entity::from_bits(id));
        diag.key.player = remap(diag.key.player)?;
        diag.target = diag.target.and_then(remap);
        diag.winner = diag.winner.and_then(remap);
        Some(diag)
    }).collect();
}

pub(crate) fn seek_fraction(state: &mut EditorState, app: &mut App, fraction: f32) {
    if !ensure(state, app) { return; }
    if let Some(s) = state.animator2d.preview.session.as_mut() {
        s.playing = false;
        let first = s.trigger - LEAD;
        let step = first + (fraction.clamp(0.0, 1.0) * (s.total_steps - first) as f32).round() as u64;
        seek(state, app, step);
    }
}

pub(crate) fn advance(state: &mut EditorState, app: &mut App, dt: f32) {
    let Some(s) = session(state) else { return };
    let changed = s.controller_revision != doc::revision(state) || s.project_revision != state.asset_index_revision
        || s.step_seconds != step_seconds(state, app) || s.author_history != author_history(app) || s.bindings != bindings(app, s.author_owner);
    let at = s.step.saturating_sub(s.trigger - LEAD);
    if changed {
        let playing = s.playing;
        exit(state);
        if ensure(state, app) {
            let s = state.animator2d.preview.session.as_mut().unwrap();
            s.playing = playing;
            let step = s.trigger - LEAD + at;
            seek(state, app, step);
        }
    }
    if !playing(state) { return; }
    let s = state.animator2d.preview.session.as_mut().unwrap();
    s.fractional_steps += f64::from(dt.max(0.0)) / s.fixed_dt;
    let steps = s.fractional_steps.floor() as u64;
    s.fractional_steps = s.fractional_steps.fract();
    if steps == 0 { return; }
    let step = s.step.saturating_add(steps).min(s.total_steps);
    s.playing = step < s.total_steps;
    seek(state, app, step);
}

pub(crate) fn begin_play(state: &mut EditorState) {
    state.animator2d.preview.edit_selection = Some((state.tools.anim_selected, state.animator2d.preview.target_side, state.tools.anim_scroll));
    state.animator2d.preview.live_parameters = None;
    doc::cancel_controller_drag(state);
    state.tools.anim_pending_src = None;
    if let Some(s) = state.animator2d.preview.session.as_mut() { s.playing = false; }
}

pub(crate) fn end_play(state: &mut EditorState, ids: &HashMap<u64, Entity>) {
    state.animator2d.preview.live_parameters = None;
    if let Some((selection, target_side, scroll)) = state.animator2d.preview.edit_selection.take() {
        state.tools.anim_selected = selection;
        state.animator2d.preview.target_side = target_side;
        state.tools.anim_scroll = scroll;
    }
    let Some(s) = state.animator2d.preview.session.as_mut() else { return };
    let rebind = |entity: Entity| ids.get(&entity.to_bits()).copied();
    if let Some(owner) = rebind(s.author_owner) {
        s.author_owner = owner;
        s.ids = std::mem::take(&mut s.ids).into_iter().filter_map(|(old, local)| Some((ids.get(&old)?.to_bits(), local))).collect();
        for (_, target) in &mut s.bindings { *target = target.and_then(rebind); }
        s.diagnostics.retain_mut(|diagnostic| {
            let Some(player) = rebind(diagnostic.key.player) else { return false };
            diagnostic.key.player = player;
            diagnostic.target = diagnostic.target.and_then(rebind);
            diagnostic.winner = diagnostic.winner.and_then(rebind);
            true
        });
    } else { state.animator2d.preview.session = None; }
}

pub(crate) fn apply_render_pose(state: &EditorState, world: &mut me_ecs::World, ids: &HashMap<u64, Entity>) {
    let Some(s) = session(state) else { return };
    let remapped = s.ids.iter().filter_map(|(author, local)| Some((local.to_bits(), *ids.get(author)?))).collect();
    s.local.world.resource::<AnimationRuntime2D>().pose().apply_to_preview(world, &remapped);
}

pub(crate) fn switch_step(tr: &AnimatorTransition, steps: u64, step_seconds: f64) -> u64 {
    if steps <= 1 { return 1; }
    let config = tr.blend_2d.sanitized();
    let (mut a, mut b) = (1, steps);
    while a < b {
        let mid = a + (b - a) / 2;
        let weight = config.curve.weight(mid as f64 * step_seconds / f64::from(config.duration_sec));
        if weight >= f64::from(config.discrete_switch_weight) { b = mid; } else { a = mid + 1; }
    }
    a
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == "Seg_Tl2dBlendSide" {
        state.animator2d.preview.target_side = !state.animator2d.preview.target_side;
        return true;
    }
    if id == "Btn_AnimBlendSelectWinner" {
        if let Some(owner) = state.inspected_entity() && let Some(winner) = diagnostics(state, app).iter().find(|d| d.key.player == owner && d.winner.is_some()).and_then(|d| d.winner) {
            crate::canvas_binding_ui::select_in_hierarchy(state, app, winner);
        }
        return true;
    }
    if id == "Btn_AnimBlendRelinkClip" {
        if state.is_playing { return true; }
        let motion = diagnostics(state, app).iter().find(|d| Some(d.key.player) == state.inspected_entity()
            && d.key.kind == me_scene::animation_2d::AnimationFaultKind2D::MotionMissing).map(|d| d.key.asset);
        if let Some(index) = motion.and_then(|guid| doc::controller(state, app)?.states.iter().position(|node| node.motion_2d.as_ref().is_some_and(|clip| clip.guid == guid))) {
            exit(state);
            state.tools.anim_selected = AnimatorSelection::State(index);
            state.tools.anim_scroll = 0.0;
            tl::command("Slot_AnimStateMotion2D", state, app);
        }
        return true;
    }
    if id == "Btn_AnimBlendReselectSlice" { return tl::reselect_blend_slice(state, app); }
    if matches!(id, "Btn_AnimPrevStop" | "Btn_AnimBlendExitPreviewScene" | "Btn_AnimBlendExitPreviewGame") { exit(state); return true; }
    if id == "Btn_AnimTransPreview" {
        if !state.is_playing && ensure(state, app) { state.focus_panel = FocusPanel::Animator; }
        return true;
    }
    if !matches!(id, "Btn_AnimPrevPre" | "Btn_AnimPrevBack" | "Btn_AnimPrevPlay" | "Btn_AnimPrevNext" | "Btn_AnimPrevJumpSwitch" | "Btn_AnimPrevEnd") { return false; }
    let Some(s) = session(state) else { return true };
    if id == "Btn_AnimPrevPlay" {
        let s = state.animator2d.preview.session.as_mut().unwrap();
        s.playing = !s.playing;
        let replay = s.playing && s.step == s.total_steps;
        let first = s.trigger - LEAD;
        if replay {
            seek(state, app, first);
            if let Some(s) = state.animator2d.preview.session.as_mut() { s.playing = true; }
        }
        return true;
    }
    let first = s.trigger - LEAD;
    let step = match id {
        "Btn_AnimPrevPre" => first,
        "Btn_AnimPrevBack" => s.step.saturating_sub(1).max(first),
        "Btn_AnimPrevNext" => s.step.saturating_add(1).min(s.total_steps),
        "Btn_AnimPrevEnd" => s.trigger + s.blend_steps.max(1) - 1,
        _ => {
            let steps = doc::controller(state, app).and_then(|ctrl| ctrl.transitions.get(s.index))
                .map_or(1, |tr| switch_step(tr, s.blend_steps, step_seconds(state, app)));
            s.trigger + steps - 1
        }
    };
    seek(state, app, step);
    if let Some(s) = state.animator2d.preview.session.as_mut() { s.playing = false; s.fractional_steps = 0.0; }
    true
}

pub(crate) fn key(code: winit::keyboard::KeyCode, ctrl: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode;
    if ctrl || !active(state) || !matches!(state.focus_panel, FocusPanel::Animator | FocusPanel::Timeline) { return false; }
    let id = match code {
        KeyCode::Space => "Btn_AnimPrevPlay",
        KeyCode::Comma => "Btn_AnimPrevBack",
        KeyCode::Period => "Btn_AnimPrevNext",
        _ => return false,
    };
    command(id, state, app)
}

pub(crate) fn banner(state: &EditorState, app: &App, wide: bool) -> Option<String> {
    let s = session(state)?;
    let tr = doc::controller(state, app)?.transitions.get(s.index)?;
    let step = s.step as i128 - s.trigger as i128 + 1;
    let weight = frame(state, app).and_then(|f| f.blend.as_ref()).map_or(if step > 0 { 1.0 } else { 0.0 }, |b| b.weight);
    let phase = if s.playing { "Playing" } else { "Paused" };
    Some(if wide { format!("ANIMATOR 2D BLEND PREVIEW · {} → {} · Step {step}/{} · w {:.0}% · {phase}", tr.from_state, tr.to_state, s.blend_steps, weight * 100.0) }
        else { format!("Blend · {step}/{} · w {:.0}%", s.blend_steps, weight * 100.0) })
}
