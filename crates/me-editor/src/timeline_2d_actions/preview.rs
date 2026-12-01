//! Preview rendering and host lifecycle for shared 2D animation.
use super::*;
use me_anim::anim2d::WrapMode2D;
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D, sample_animation_preview_2d, sprite_reference_2d, validate_sprite_references_2d};

pub(crate) fn advance(state: &mut EditorState, dt: f32) {
    let Some(preview) = state.anim2d.preview else { return };
    if !preview.playing || state.is_playing { return; }
    let Some(clip) = state.anim2d.documents.get(&preview.guid).map(|doc| &doc.value) else { return };
    let duration = clip.duration_ticks;
    let elapsed = preview.fraction + f64::from(dt.max(0.0)) * f64::from(clip.ticks_per_second);
    let total = preview.tick + elapsed.floor() as u32;
    let preview = state.anim2d.preview.as_mut().unwrap();
    preview.fraction = elapsed.fract();
    preview.tick = if clip.wrap_mode == WrapMode2D::Loop { total % duration } else { total.min(duration) };
    preview.playing = clip.wrap_mode == WrapMode2D::Loop || total < duration;
    state.anim2d.cursor = preview.tick;
}

pub(crate) fn begin_play(state: &mut EditorState, app: &mut App) {
    crate::animator_blend_preview::begin_play(state);
    state.anim2d.suspended = state.anim2d.preview.take();
    if app.world.query::<&AnimationPlayer2D>().iter(&app.world).next().is_none() { return; }
    app.world.resource_mut::<me_app::Time>().fixed_accumulator = 0.0;
    let draft = state.animator2d.active.as_ref().filter(|_| crate::inspector_anim2d::controller_dirty(state)).cloned()
        .zip(crate::inspector_anim2d::controller(state, app).cloned());
    let assets: Result<AnimationAssets2D, String> = if let Some((reference, ctrl)) = draft { AnimationAssets2D::load_preview(&mut app.world, &state.project_root, &reference, ctrl) }
        else { AnimationAssets2D::load(&mut app.world, &state.project_root) };
    let mut assets = match assets {
        Ok(assets) => assets,
        Err(error) => { state.log("WARN", format!("Animation 2D: {error}")); return; }
    };
    let references = assets.sprite_references().iter().cloned().collect::<Vec<_>>();
    state.anim2d.source_revision = None;
    if let Some(result) = refresh_sources(state, references) {
        match result {
            Ok(mut sprites) => assets.validate_sprites(&mut sprites),
            Err(error) => state.log("WARN", format!("Animation 2D Sprite assets: {error}")),
        }
    }
    AnimationRuntime2D::begin(&mut app.world, assets);
}

pub(crate) fn end_play(state: &mut EditorState, ids: &HashMap<u64, Entity>) {
    crate::animator_blend_preview::end_play(state, ids);
    crate::inspector_anim2d::remap_owner(state, ids);
    state.anim2d.owner = state.anim2d.owner.and_then(|owner| ids.get(&owner.to_bits()).copied());
    state.anim2d.preview = state.anim2d.suspended.take().and_then(|mut preview| {
        preview.owner = *ids.get(&preview.owner.to_bits())?;
        Some(preview)
    });
    state.anim2d.logged.clear();
    state.anim2d.source_revision = None;
}

fn pose(state: &EditorState, app: &App) -> Option<me_scene::animation_2d::AnimationPose2D> {
    let preview = state.anim2d.preview?;
    let clip = &state.anim2d.documents.get(&preview.guid)?.value;
    let player = app.world.get::<AnimationPlayer2D>(preview.owner)?;
    if !player.enabled || !EditorState::is_entity_active(app, preview.owner) { return Some(Default::default()); }
    Some(sample_animation_preview_2d(&app.world, preview.owner, preview.guid, clip, f64::from(preview.tick.min(clip.duration_ticks)), &state.anim2d.sprite_faults))
}

pub(crate) fn refresh_diagnostics(state: &mut EditorState, app: &mut App) {
    if state.is_playing {
        if let Some(runtime) = app.world.get_resource::<AnimationRuntime2D>() {
            let references = runtime.assets().sprite_references().iter().cloned().collect::<Vec<_>>();
            if let Some(Ok(mut sprites)) = refresh_sources(state, references) {
                app.world.resource_mut::<AnimationRuntime2D>().assets_mut().validate_sprites(&mut sprites);
                AnimationRuntime2D::refresh(&mut app.world);
            }
        }
        if let Some(mut runtime) = app.world.get_resource_mut::<AnimationRuntime2D>() {
            crate::animator_blend_preview::refresh_live_parameters(state, &mut runtime);
            state.anim2d.runtime_tick = state.anim2d.owner.and_then(|owner| runtime.frame(owner)).and_then(|frame| frame.tick).map(|tick| tick.floor() as u32);
            state.anim2d.diagnostics = runtime.pose().diagnostics().to_vec();
            for diagnostic in runtime.take_diagnostics() { state.log("WARN", format!("Animation 2D {:?}: {}", diagnostic.key.kind, diagnostic.detail)); }
        }
        return;
    }
    state.anim2d.runtime_tick = None;
    let refs: Vec<_> = clip(state).into_iter().flat_map(AnimationClip2D::sprite_frames).map(sprite_reference_2d)
        .collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    if refs.is_empty() { state.anim2d.sprite_faults.clear(); }
    if let Some(result) = refresh_sources(state, refs) {
        let refs = &state.anim2d.source_signature;
        state.anim2d.sprite_faults = match result {
            Ok(mut assets) => validate_sprite_references_2d(&mut assets, refs.iter().cloned()),
            Err(error) => refs.iter().map(|reference| (reference.clone(), error.clone())).collect(),
        };
    }
    let preview = pose(state, app);
    let inspected = if preview.is_none() {
        state.anim2d.owner.zip(state.anim2d.active.as_ref()).zip(clip(state)).map(|((owner, reference), clip)| {
            sample_animation_preview_2d(&app.world, owner, reference.guid, clip, f64::from(state.anim2d.cursor), &state.anim2d.sprite_faults)
        })
    } else { None };
    let diagnostics = preview.as_ref().or(inspected.as_ref()).map_or(&[][..], |pose| pose.diagnostics());
    let seen = if preview.is_some() { diagnostics.iter().map(|d| d.key.clone()).collect() } else { HashSet::new() };
    for diagnostic in diagnostics.iter().filter(|d| seen.contains(&d.key) && !state.anim2d.logged.contains(&d.key)).cloned().collect::<Vec<_>>() {
        state.log("WARN", format!("Animation 2D {:?}: {}", diagnostic.key.kind, diagnostic.detail));
    }
    state.anim2d.logged = seen;
    state.anim2d.diagnostics = diagnostics.to_vec();
}

fn source_stamp(path: &Path) -> SpriteStamp {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    (modified(path), modified(&AssetMeta::sidecar_path(path)))
}

fn refresh_sources(state: &mut EditorState, references: Vec<me_render::sprite_assets::SpriteReference>) -> Option<Result<me_render::sprite_assets::SpriteAssets, String>> {
    let now = std::time::Instant::now();
    let changed = state.anim2d.source_revision != Some(state.asset_index_revision) || state.anim2d.source_signature != references;
    if !changed && state.anim2d.source_checked_at.is_some_and(|last| now - last < std::time::Duration::from_millis(250)) { return None; }
    state.anim2d.source_checked_at = Some(now);
    if !changed && !state.anim2d.source_stamps.iter().any(|(path, stamp)| source_stamp(path) != *stamp) { return None; }
    state.anim2d.source_revision = Some(state.asset_index_revision);
    state.anim2d.source_signature = references;
    state.anim2d.source_stamps.clear();
    if state.anim2d.source_signature.is_empty() { return None; }
    let assets = me_render::sprite_assets::SpriteAssets::open(&state.project_root);
    let mut watched = std::collections::BTreeSet::new();
    for reference in &state.anim2d.source_signature {
        if let Some(path) = assets.as_ref().ok().and_then(|assets| assets.source_path(reference)) {
            watched.insert(path.to_owned());
        } else if !reference.path.is_empty() && Path::new(&reference.path).components().all(|part| matches!(part, std::path::Component::Normal(_))) {
            watched.insert(state.project_root.join(&reference.path));
        }
    }
    state.anim2d.source_stamps = watched.into_iter().map(|path| { let stamp = source_stamp(&path); (path, stamp) }).collect();
    Some(assets)
}

/// Build extractable data from the current author snapshot and sampled pose.
pub(crate) fn render_app(state: &EditorState, author: &mut App, preview: &mut Option<App>) -> bool {
    let blend = crate::animator_blend_preview::active(state);
    let pose = (!blend).then(|| pose(state, author)).flatten();
    if !blend && pose.is_none() { return false; }
    let snapshot = me_scene::capture_scene_snapshot(&mut author.world, "Animation 2D Preview");
    let preview = preview.get_or_insert_with(|| {
        let mut app = App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin)
            .add_plugin(me_scene::ScenePlugin).add_plugin(me_ui_bridge::GameUiBridgePlugin);
        app
    });
    let ids = me_scene::restore_scene_snapshot(&mut preview.world, &snapshot);
    if let Some(pose) = pose { pose.apply_to_preview(&mut preview.world, &ids); }
    else { crate::animator_blend_preview::apply_render_pose(state, &mut preview.world, &ids); }
    if let Some(pipeline) = author.world.get_resource::<me_render::RenderPipelineAsset>() {
        preview.world.insert_resource(pipeline.clone());
    }
    preview.world.insert_resource(crate::game_input::game_viewport_metrics(&author.world));
    preview.tick_edit_only();
    true
}
