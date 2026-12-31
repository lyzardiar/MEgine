//! Preview rendering and host lifecycle for shared 2D animation.
use super::*;
use me_ecs::bevy_ecs;
use me_anim::anim2d::WrapMode2D;
use me_scene::animation_2d::{AnimationAssets2D, AnimationRuntime2D, sample_animation_preview_2d, sprite_reference_2d, validate_sprite_references_2d};

pub(crate) fn advance(state: &mut EditorState, dt: f32) {
    crate::animator_override_preview::advance(state, dt);
    let Some(preview) = state.anim2d.preview else { return };
    if !preview.playing || state.is_playing || crate::inspector_image_fill_actions::recording_drag_active(state) { return; }
    let Some(clip) = state.anim2d.documents.get(&preview.guid).map(|doc| &doc.value) else { return };
    let duration = clip.duration_ticks;
    let elapsed = preview.fraction + f64::from(dt.max(0.0)) * f64::from(clip.ticks_per_second);
    let total = preview.tick.saturating_add(elapsed.floor() as u32);
    let tick = if clip.wrap_mode == WrapMode2D::Loop { total % duration } else { total.min(duration) };
    let now = std::time::Instant::now();
    if state.anim2d.preview_event_until.is_none_or(|until| until <= now) {
        state.anim2d.preview_event_tick = None;
        state.anim2d.preview_event_until = None;
    }
    if total > preview.tick {
        let split = clip.events.partition_point(|event| event.tick <= tick);
        let last = clip.events[..split].last().filter(|event| total >= duration && clip.wrap_mode == WrapMode2D::Loop || event.tick > preview.tick)
            .or_else(|| clip.events.last().filter(|_| total >= duration && clip.wrap_mode == WrapMode2D::Loop));
        if let Some(event) = last {
            state.anim2d.preview_event_tick = Some(event.tick);
            state.anim2d.preview_event_until = Some(now + std::time::Duration::from_millis(180));
        }
    }
    let preview = state.anim2d.preview.as_mut().unwrap();
    preview.fraction = elapsed.fract();
    preview.tick = tick;
    preview.playing = clip.wrap_mode == WrapMode2D::Loop || total < duration;
    state.anim2d.cursor = preview.tick;
}

mod shared_parts;

pub(crate) fn refresh_shared_parts(state: &mut EditorState, app: &mut App) -> bool {
    shared_parts::refresh(state, app, false)
}

pub(crate) fn begin_play(state: &mut EditorState, app: &mut App) {
    state.anim2d.finish_key_edit_drag(true);
    super::events::cancel_drag(state);
    curve::cancel(state);
    state.anim2d.dragged_tick = None;
    state.anim2d.suspended = state.anim2d.preview.take();
    begin_fixed_runtime(state, app);
}

pub(crate) fn begin_fixed_runtime(state: &mut EditorState, app: &mut App) {
    crate::inspector_skin2d::refresh_rigs(state, app);
    shared_parts::refresh(state, app, true);
    if app.world.query::<&AnimationPlayer2D>().iter(&app.world).next().is_none()
        && app.world.resource::<me_scene::sprite_parts_2d::SpritePartRuntime2D>().is_empty() { return; }
    app.world.resource_mut::<me_app::Time>().fixed_accumulator = 0.0;
    let documents = crate::inspector_anim2d::play_override_documents(state);
    let mut assets = match AnimationAssets2D::load_with_controller_overrides(&mut app.world, &state.project_root, &documents) {
        Ok(assets) => assets,
        Err(error) => { state.log("WARN", format!("Animation 2D: {error}")); return; }
    };
    state.anim2d.runtime_clip = state.anim2d.active.as_ref().and_then(|reference| assets.clip(reference).ok()).cloned();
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
    state.skin2d.invalidate();
    state.skin2d.bone = state.skin2d.bone.and_then(|(entity, joint)| ids.get(&entity.to_bits()).map(|&e| (e, joint)));
    state.anim2d.owner = state.anim2d.owner.and_then(|owner| ids.get(&owner.to_bits()).copied());
    state.anim2d.preview = state.anim2d.suspended.take().and_then(|mut preview| {
        preview.owner = *ids.get(&preview.owner.to_bits())?;
        Some(preview)
    });
    state.anim2d.runtime_tick = None;
    state.anim2d.runtime_clip = None;
    if let Some(preview) = state.anim2d.preview { state.anim2d.cursor = preview.tick; }
    state.anim2d.logged.clear();
    state.anim2d.source_revision = None;
}

pub(crate) fn pose(state: &EditorState, app: &App) -> Option<me_scene::animation_2d::AnimationPose2D> {
    let preview = state.anim2d.preview?;
    let draft = crate::inspector_image_fill_actions::recording_clip(state, app);
    let clip = draft.as_deref().or_else(|| curve::draft_clip(state, preview.guid)).unwrap_or(&state.anim2d.documents.get(&preview.guid)?.value);
    let player = app.world.get::<AnimationPlayer2D>(preview.owner)?;
    if !player.enabled || !EditorState::is_entity_active(app, preview.owner) { return Some(Default::default()); }
    Some(sample_animation_preview_2d(&app.world, preview.owner, preview.guid, clip, f64::from(preview.tick.min(clip.duration_ticks)), &state.anim2d.sprite_faults))
}

pub(crate) fn image_fill_amount(state: &EditorState, app: &App, entity: Entity) -> Option<f32> {
    if let Some((target, amount)) = crate::inspector_image_fill_actions::recording_preview(state, app) && target == entity { return Some(amount); }
    let property = TrackProperty2D::ImageFillAmount;
    if state.is_playing || !crate::inspector_image_fill_actions::drag_active(state) && !super::driven(state, &app.world, entity, &[property]) { return None; }
    pose(state, app)?.writes().iter().find_map(|write| {
        if let me_scene::animation_2d::AnimationValue2D::FillAmount(amount) = &write.value && write.channel.target == entity {
            Some(*amount)
        } else { None }
    })
}

pub(crate) fn refresh_diagnostics(state: &mut EditorState, app: &mut App) {
    crate::inspector_skin2d::refresh_rigs(state, app);
    if !state.is_playing && refresh_shared_parts(state, app) { app.tick_edit_only(); }
    crate::inspector_ik2d::refresh_console(state, &mut app.world);
    if state.is_playing {
        if let Some(runtime) = app.world.get_resource::<AnimationRuntime2D>() {
            let references = runtime.assets().sprite_references().iter().cloned().collect::<Vec<_>>();
            if let Some(Ok(mut sprites)) = refresh_sources(state, references) {
                app.world.resource_mut::<AnimationRuntime2D>().assets_mut().validate_sprites(&mut sprites);
                AnimationRuntime2D::refresh(&mut app.world);
            }
        }
        if let Some(mut runtime) = app.world.get_resource_mut::<AnimationRuntime2D>() {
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
    let seen: HashSet<_> = diagnostics.iter().filter(|d| preview.is_some() || d.key.kind == me_scene::animation_2d::AnimationFaultKind2D::UnknownJointTrack).map(|d| d.dedup_key()).collect();
    for diagnostic in diagnostics.iter().filter(|d| seen.contains(&d.dedup_key()) && !state.anim2d.logged.contains(&d.dedup_key())).cloned().collect::<Vec<_>>() {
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
#[derive(me_ecs::Resource)]
struct PreviewRigs(u64);

#[derive(me_ecs::Resource)]
struct TransportTargets { session: u64, bindings: Vec<(Entity, Entity)> }

fn update_transport(world: &mut World, author: &App, p: &crate::timeline_panel::preview::Preview) -> bool {
    if world.get_resource::<TransportTargets>().is_none_or(|targets| targets.session != p.session) { return false; }
    world.resource_scope(|world, targets: me_ecs::Mut<TransportTargets>| {
        // Rebuild from the author snapshot if a binding disappeared, including a reused entity slot.
        let mut bindings = targets.bindings.iter();
        for (source, pose) in p.samples(author) {
            let Some(&(bound, target)) = bindings.next() else { return false; };
            if bound != source { return false; }
            let Some(mut tr) = world.get_mut::<me_ecs::LocalTransform>(target) else { return false; };
            *tr = pose;
        }
        bindings.next().is_none()
    })
}

pub(crate) fn render_app(state: &EditorState, author: &mut App, preview: &mut Option<App>) -> bool {
    let transport = crate::timeline_panel::preview::active(state, author);
    // Persist the sandbox only for the current 3D transport session. Scene transactions end the session.
    if let Some(p) = &transport && let Some(app) = preview.as_mut() && update_transport(&mut app.world, author, p) {
        app.world.insert_resource(crate::game_input::game_viewport_metrics(&author.world));
        app.tick_edit_only();
        return true;
    }
    let animator = if transport.is_none() { crate::animator_override_preview::pose(state) } else { None };
    let timeline = if transport.is_none() && animator.is_none() { pose(state, author) } else { None };
    if transport.is_none() && animator.is_none() && timeline.is_none() { return false; }
    let restore_effect = crate::inspector_graphic_effects::apply_preview(state, &mut author.world);
    let snapshot = me_scene::capture_scene_snapshot(&mut author.world, "Animation Preview");
    if let Some(restore) = restore_effect { restore.restore(&mut author.world); }
    let preview = preview.get_or_insert_with(|| {
        let mut app = App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin)
            .add_plugin(me_scene::ScenePlugin).add_plugin(me_ui_bridge::GameUiBridgePlugin)
            .add_plugin(me_scene::animation_2d::AnimationPlugin2D);
        app
    });
    preview.world.remove_resource::<TransportTargets>();
    let ids = me_scene::restore_scene_snapshot(&mut preview.world, &snapshot);
    let camera = crate::game_input::camera::selected(&author.world).and_then(|entity| ids.get(&entity.to_bits()).copied());
    crate::game_input::camera::set(&mut preview.world, camera);
    if let Some(p) = transport {
        let mut bindings = Vec::new();
        for (source, tr) in p.samples(author) {
            let Some(&target) = ids.get(&source.to_bits()) else { return false; };
            preview.world.entity_mut(target).insert(tr);
            bindings.push((source, target));
        }
        preview.world.insert_resource(TransportTargets { session: p.session, bindings });
        // Scene serialization intentionally omits renderer-local mesh handles and texture layers.
        for (&source, &target) in &ids {
            if let Some(mesh) = author.world.get::<me_render::MeshRenderer>(me_ecs::Entity::from_bits(source)) {
                preview.world.entity_mut(target).insert(*mesh);
            }
        }
    }
    if let Some(draft) = author.world.get_resource::<me_render::SpriteAdaptivePreview>()
        && let Some(&target) = ids.get(&draft.0.to_bits()) && draft.for_entity(draft.0).is_some()
    {
        preview.world.insert_resource(me_render::SpriteAdaptivePreview(target, draft.1, draft.2.clone()));
    } else { preview.world.remove_resource::<me_render::SpriteAdaptivePreview>(); }
    if preview.world.get_resource::<PreviewRigs>().is_none_or(|revision| revision.0 != state.skin2d.revision) {
        me_render::SpriteRigAssets2D::sync(&mut preview.world, &state.project_root);
        preview.world.insert_resource(PreviewRigs(state.skin2d.revision));
    }
    me_scene::sprite_parts_2d::SpritePartRuntime2D::load_preview(&mut preview.world, &author.world);
    if let Some((pose, sandbox_ids)) = animator {
        let targets = sandbox_ids.iter().filter_map(|(author, sandbox)| ids.get(author).map(|&target| (sandbox.to_bits(), target))).collect();
        pose.apply_to_preview(&mut preview.world, &targets);
    } else if let Some(pose) = timeline {
        pose.apply_to_preview(&mut preview.world, &ids);
        if let Some((entity, amount)) = crate::inspector_image_fill_actions::recording_preview(state, author)
            && let Some(&target) = ids.get(&entity.to_bits()) && let Some(mut image) = preview.world.get_mut::<me_scene::UiImage>(target) { image.fill.amount = amount; }
    }
    if let Some((entity, translation)) = crate::scene_ik2d_overlay::preview_translation(state)
        && let Some(target) = ids.get(&entity.to_bits()) && let Some(mut transform) = preview.world.get_mut::<me_ecs::LocalTransform>(*target) { transform.translation = translation; }
    me_scene::sprite_parts_2d::SpritePartRuntime2D::refresh_pose(&mut preview.world);
    if let Some(pipeline) = author.world.get_resource::<me_render::RenderPipelineAsset>() {
        preview.world.insert_resource(pipeline.clone());
    }
    if let Some(fonts) = author.world.get_resource::<me_ui_bridge::CanvasFontAssets>() { preview.world.insert_resource(fonts.clone()); }
    preview.world.insert_resource(crate::game_input::game_viewport_metrics(&author.world));
    preview.tick_edit_only();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline_2d_actions::{self as tl, commands};
    use me_base::SpriteDrawMode;
    use me_scene::{UiCanvas, UiImage};
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use crate::inspector_image_fill_actions::SLIDER;

    #[test]
    fn image_fill_timeline_keys_drive_inspector_until_preview_exits() {
        let mut app = App::new();
        let mut state = EditorState::default();
        let canvas = app.world.spawn(UiCanvas::default()).id();
        let image = app.world.spawn((me_ecs::ParentEntity(canvas), UiImage { draw_mode: SpriteDrawMode::Filled, ..UiImage::default() }, AnimationPlayer2D::default())).id();
        let reference = ClipRef { guid: AssetGuid::from_hash(b"image fill"), path: "Fill.anim2d.ron".into() };
        state.anim2d.documents.insert(reference.guid, History::new(AnimationClip2D::default(), String::new()));
        state.anim2d.active = Some(reference);
        state.anim2d.owner = Some(image);

        let index = PROPERTIES.iter().position(|&property| property == TrackProperty2D::ImageFillAmount).unwrap();
        assert!(tl::command(&format!("Anim2dAddTrack_0_{index}"), &mut state, &mut app));
        assert_eq!(clip(&state).unwrap().tracks[0].kind.property(), TrackProperty2D::ImageFillAmount);
        assert!(tl::command("Btn_Tl2dAddKey", &mut state, &mut app));
        let field = "Input_Tl2dValue_0";
        assert_eq!(commands::field_value(&state, &app, field).as_deref(), Some("1"));
        state.numeric_draft = "0".into();
        assert!(tl::commit_field(&mut state, &mut app, field));
        state.numeric_draft = "1.25".into();
        assert!(tl::commit_field(&mut state, &mut app, field));
        assert_eq!(commands::field_value(&state, &app, field).as_deref(), Some("0"));
        state.anim2d.seek(60);
        assert!(tl::command("Btn_Tl2dAddKey", &mut state, &mut app));
        state.anim2d.seek(15);
        assert!(tl::driven(&state, &app.world, image, &[TrackProperty2D::ImageFillAmount]));
        assert_eq!(image_fill_amount(&state, &app, image), Some(0.25));

        let inspect = |state: &EditorState, expected: f32, driven: bool| {
            let mut tree = UiTree::new();
            let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
            crate::inspector_2d::build(&mut tree, &app, state, root, image);
            assert_eq!(tree.iter().any(|(_, node)| node.name == "Anim2dDrivenPreview"), driven);
            let (_, value) = tree.iter().find(|(_, node)| node.name == "CanvasEdit_UiImgFillAmount::Value").unwrap();
            assert!(matches!(&value.kind, WidgetKind::Label { text, .. } if text == &format!("{expected:.2}")));
            let (_, slider) = tree.iter().find(|(_, node)| node.name == SLIDER).unwrap();
            let (_, handle) = tree.iter().find(|(_, node)| node.name == format!("{SLIDER}::Handle")).unwrap();
            let travel = (slider.style.width.unwrap() - 12.0).max(0.0);
            assert_eq!(handle.style.absolute_pos.unwrap()[0], travel * expected);
        };
        inspect(&state, 0.25, true);
        state.anim2d.exit_preview();
        assert_eq!(image_fill_amount(&state, &app, image), None);
        assert_eq!(app.world.get::<UiImage>(image).unwrap().fill.amount, 1.0);
        inspect(&state, 1.0, false);
    }
}
