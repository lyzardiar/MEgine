use super::*;

// The main Component menu follows Hierarchy, even while the Inspector is pinned.
pub(crate) fn targets(state: &EditorState) -> &[Entity] {
    if state.open_menu == OpenMenu::Component { state.selected_entities() } else { state.inspected_entities() }
}

pub(super) fn reason(state: &EditorState, app: &App, entities: &[Entity], kind: Kind) -> &'static str {
    if entities.is_empty() { return "Select a GameObject"; }
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() { return "Read-only while playing"; }
    if !supports(kind) || matches!(kind, Kind::Transform | Kind::Material) { return "Cannot add separately"; }
    let mut missing = false;
    for &e in entities {
        let add = match kind { Kind::Standard(k) => Some(k.add_id()), Kind::CanvasControl(k) => Some(k.add_id()), Kind::UiButton => Some("Add2D_Button"), _ => None };
        if let Some(id) = add && let Some(reason) = crate::canvas_ops::scrollbar::mount_blocker(state, &app.world, e, id) { return reason; }
        if state.locked_entities.contains(&e.to_bits()) { return "Object is locked"; }
        if app.world.get::<LocalTransform>(e).is_none() { return "Select a GameObject"; }
        if exists(app, e, kind) { continue; }
        if kind == Kind::CharacterController3D && let Err(reason) = me_scene::physics_3d_inspector::CHARACTER_CONTROLLER_3D.can_add(&app.world, e) { return reason; }
        if kind == Kind::Camera && app.world.get::<me_render::VirtualCamera2D>(e).is_some() { return "Use a separate object for a Camera"; }
        if matches!(kind, Kind::GraphicEffect(_)) && let Some(reason) = crate::inspector_graphic_effects::host_reason(&app.world, Some(e)) { return reason; }
        if kind == Kind::ContentSizeFitter {
            let reason = crate::canvas_layout_actions::content_fit::add_reason(&app.world, Some(e));
            if !reason.is_empty() { return reason; }
        }
        if matches!(kind, Kind::LayoutElement | Kind::LayoutGroup) {
            if kind == Kind::LayoutElement && app.world.get::<me_scene::UiCanvas>(e).is_some() { return "Canvas root is not arranged by a parent group"; }
            if app.world.get::<me_scene::RectTransform>(e).is_none() { return "Requires Rect Transform"; }
        }
        if matches!(kind, Kind::RigidBody2D | Kind::Collider2D) && app.world.get::<me_physics::CompositeCollider2D>(e).is_some() { return crate::physics_2d::composite::GROUP_CONFLICT; }
        if matches!(kind, Kind::UiImage | Kind::UiButton) && app.world.get::<me_scene::UiRawImage>(e).is_some() { return "Conflicts with Raw Image"; }
        let reason = match kind {
            Kind::UiMask => crate::inspector_2d::inspector_ui_mask_actions::add_reason(&app.world, Some(e)),
            Kind::UiRawImage => crate::inspector_raw_image::add_reason(state, app, Some(e)),
            _ => "",
        };
        if !reason.is_empty() { return reason; }
        if LIGHTS.contains(&kind) && LIGHTS.iter().any(|k| exists(app, e, *k)) { return "Change Light Type"; }
        missing = true;
    }
    if missing { "" } else { "Already added" }
}

pub(crate) fn replace_reason(state: &EditorState, app: &App, kind: Kind) -> &'static str {
    use me_anim::anim2d::TrackProperty2D::*;
    let properties: &[_] = match kind {
        Kind::Sprite => &[SpriteFrame, SpriteRgb, SpriteOpacity],
        Kind::UiImage => &[ImageFrame, ImageRgb, ImageOpacity, ImageFillAmount],
        Kind::UiText => &[TextRgb, TextOpacity],
        _ => return "",
    };
    for &e in state.inspected_entities() {
        if crate::timeline_2d_actions::driven(state, &app.world, e, properties) { return "Driven by animation preview"; }
        if kind == Kind::Sprite && app.world.get::<me_render::SpriteSkin2D>(e).is_some() { return "Required by Sprite Skin 2D"; }
    }
    ""
}

pub(crate) fn remove_reason(state: &EditorState, app: &App, kind: Kind) -> &'static str {
    for &e in state.inspected_entities() {
        match kind {
            Kind::MeshFilter | Kind::MeshRenderer | Kind::RigidBody | Kind::Collider => {
                let reason = super::super::components::remove_reason(state, app, e, kind);
                if !reason.is_empty() { return reason; }
            }
            Kind::UiImage if app.world.get::<UiButton>(e).is_some() => return "Required by Button",
            Kind::UiImage if app.world.get::<me_scene::UiMask>(e).is_some() => return "Required by Mask",
            Kind::CanvasScaler if exists(app, e, Kind::UiCanvas) => return "Required by Canvas",
            Kind::UiText if app.world.get::<me_scene::UiTextLinks>(e).is_some() => return "Required by Text Links",
            Kind::UiText if app.world.get::<me_scene::LocalizedTextBinding>(e).is_some() => return "Required by Localized Text",
            _ => {}
        }
    }
    crate::inspector_camera_follow_2d::actions::camera_remove_reason(state, app, kind)
}

pub(super) fn expand(state: &mut EditorState, kind: Kind) {
    match kind {
        Kind::MeshFilter | Kind::MeshRenderer => { state.fold_mesh_filter = false; state.fold_mesh = false; }
        Kind::Sprite => { state.canvas_fields_folded.remove("Fold_Sprite"); }
        Kind::UiImage => { state.canvas_fields_folded.remove("Fold_UiImage"); }
        Kind::UiRawImage => { state.canvas_fields_folded.remove(crate::inspector_raw_image::FOLD); }
        Kind::UiText => { state.canvas_fields_folded.remove("Fold_UiText"); }
        Kind::UiButton => { state.canvas_fields_folded.remove("Fold_UiButton"); }
        Kind::UiCanvas | Kind::CanvasScaler => {
            state.canvas_fields_folded.remove("Fold_Canvas");
            state.canvas_fields_folded.remove("Fold_CanvasScaler");
        }
        Kind::CanvasGroup => { state.canvas_fields_folded.remove("Fold_CanvasGroup"); }
        Kind::UiMask => { state.canvas_fields_folded.remove("Fold_UiMask"); }
        Kind::GraphicEffect(effect) => state.graphic_effects.collapsed[effect as usize] = false,
        Kind::LayoutElement => { state.canvas_fields_folded.remove(crate::canvas_layout_actions::ELEMENT_FOLD); }
        Kind::LayoutGroup => { state.canvas_fields_folded.remove(crate::canvas_layout_actions::GROUP_FOLD); }
        Kind::ContentSizeFitter => { state.canvas_fields_folded.remove(crate::canvas_layout_actions::content_fit::FOLD); }
        Kind::AspectRatioFitter => { state.canvas_fields_folded.remove(crate::canvas_layout_actions::aspect::FOLD); }
        Kind::Standard(control) => { state.canvas_fields_folded.remove(control.header().0); }
        Kind::CanvasControl(control) => { state.canvas_fields_folded.remove(control.fold_id()); }
        Kind::DirectionalLight => state.fold_directional_light = false,
        Kind::PointLight => state.fold_point_light = false,
        Kind::SpotLight => state.fold_light = false,
        Kind::Camera => state.fold_camera = false,
        Kind::RigidBody => state.fold_rigidbody = false,
        Kind::Collider => state.fold_collider = false,
        Kind::CharacterController3D => { state.canvas_fields_folded.remove(crate::inspector_components::physics_3d::advanced::FOLD); }
        Kind::RigidBody2D => { state.canvas_fields_folded.remove("P2FoldBody"); }
        Kind::Collider2D => { state.canvas_fields_folded.remove("P2FoldCollider"); }
        Kind::AudioSource => state.fold_audio = false,
        Kind::AudioListener => state.audio.fold_listener = false,
        Kind::Timeline => state.fold_timeline = false,
        Kind::Animator => state.fold_animator = false,
        _ => {}
    }
}

pub(super) fn insert(state: &mut EditorState, app: &mut App, entities: Vec<Entity>, kind: Kind, value: Value, verb: &str) {
    let edits = entities.into_iter().filter(|&e| !exists(app, e, kind)).map(|e| (e, value.clone().section(kind, app, e))).collect();
    if !commit_components(state, app, kind, edits, verb) { return; }
    if matches!(kind, Kind::RigidBody2D | Kind::Collider2D) { state.set_scene_2d(true, app); }
    if requires_rect(kind) { state.set_rect_tool(true); }
}

pub(crate) fn add(state: &mut EditorState, app: &mut App, entities: Vec<Entity>, id: &str) {
    let Some(kind) = kind_for_add(id) else { return; };
    if kind == Kind::LayoutGroup && let [e] = entities.as_slice() && exists(app, *e, kind) {
        crate::canvas_layout_actions::switch_kind(state, app, &entities, crate::canvas_layout_actions::kind_named(&id[6..]).unwrap());
        return;
    }
    let reason = reason(state, app, &entities, kind);
    if kind == Kind::LayoutElement && entities.len() == 1 && reason == "Already added" { expand(state, kind); return; }
    if !reason.is_empty() { state.status_message = reason.into(); return; }
    if matches!(kind, Kind::AudioSource | Kind::AudioListener) {
        let missing = entities.into_iter().filter(|&e| !exists(app, e, kind)).collect::<Vec<_>>();
        audio::actions::add(state, app, missing, kind == Kind::AudioListener);
        return;
    }
    if kind == Kind::Animator {
        let edits = entities.into_iter().filter(|&e| !exists(app, e, kind)).map(|e| {
            let controller = if id == "AddComp_AnimatorExample" { AnimatorController::default_locomotion() } else { default_animator(app, e) };
            (e, Value::Animator(Box::new(controller)))
        }).collect();
        commit_components(state, app, kind, edits, "Add");
        return;
    }
    let Some(mut value) = Value::defaults(kind) else { return; };
    match &mut value {
        Value::LayoutGroup(group) => group.kind = crate::canvas_layout_actions::kind_named(&id[6..]).unwrap(),
        Value::Body3D(body) if id == "rigidbody_static" => body.kind = me_physics::BodyKind::Fixed,
        Value::Collider3D(col) => {
            let shape = match id {
                "AddComp_SphereCollider3D" | "collider_sphere" => 1,
                "AddComp_CapsuleCollider3D" | "collider_capsule" => 2,
                _ => 0,
            };
            col.shape = crate::inspector_components::physics_3d::default_shape(shape);
        }
        Value::Collider2D(col) => {
            let Some(shape) = crate::physics_2d::shape_for(id) else { return; };
            col.shape = shape;
        }
        _ => {}
    }
    insert(state, app, entities, kind, value, "Add");
}

pub(crate) fn filter_menu(entries: &mut Vec<MenuEntry>, state: &EditorState, app: &App) {
    let entities = targets(state);
    if entities.len() <= 1 { return; }
    entries.retain_mut(|entry| match entry {
        MenuEntry::Item { id, shortcut, enabled, .. } => {
            let Some(kind) = kind_for_add(id) else { return false; };
            let reason = reason(state, app, entities, kind);
            *enabled = reason.is_empty();
            *shortcut = if *enabled && entities.iter().any(|&e| exists(app, e, kind)) { "Add to missing".into() } else { reason.into() };
            true
        }
        MenuEntry::Submenu { children, enabled, .. } => {
            filter_menu(children, state, app);
            *enabled = !children.is_empty();
            !children.is_empty()
        }
        MenuEntry::Separator => false,
    });
}

pub(crate) struct Flag {
    pub kind: Kind,
    pub id: &'static str,
    pub label: &'static str,
    pub read: fn(&App, Entity) -> Option<bool>,
    write: fn(&mut Value, bool),
}

macro_rules! flag {
    ($kind:ident, $id:literal, $label:literal, $component:ty, $variant:ident.$member:ident $([$index:literal])?) => {
        Flag { kind: Kind::$kind, id: $id, label: $label, read: |app, e| Some(app.world.get::<$component>(e)?.$member$([$index])?),
            write: |value, checked| if let Value::$variant(v, ..) = value { v.$member$([$index])? = checked; } }
    };
}

pub(crate) const FLAGS: &[Flag] = &[
    flag!(Sprite, "SpriteEnableToggle", "Enabled", SpriteRenderer, Sprite.enabled),
    flag!(Sprite, "SpriteFlipXToggle", "Flip X", SpriteRenderer, Sprite.flip_x),
    flag!(Sprite, "SpriteFlipYToggle", "Flip Y", SpriteRenderer, Sprite.flip_y),
    flag!(UiImage, "UiImgPreserveAspectToggle", "Preserve Aspect", UiImage, Image.preserve_aspect),
    flag!(UiImage, "UiImgRaycastToggle", "Raycast Target", UiImage, Image.raycast_target),
    flag!(UiImage, "UiImgClipToggle", "Clip Children", UiImage, Image.clip_children),
    flag!(UiText, "UiTextWrapToggle", "Word Wrap", UiText, Text.wrap),
    flag!(UiText, "UiTextRaycastToggle", "Raycast Target", UiText, Text.raycast_target),
    flag!(UiButton, "UiBtnInteractableToggle", "Interactable", UiButton, Button.interactable),
    flag!(CanvasGroup, "CanvasGroupInteractableToggle", "Interactable", me_scene::CanvasGroup, CanvasGroup.interactable),
    flag!(CanvasGroup, "CanvasGroupBlocksRaycastsToggle", "Blocks Raycasts", me_scene::CanvasGroup, CanvasGroup.blocks_raycasts),
    flag!(CanvasGroup, "CanvasGroupIgnoreParentToggle", "Ignore Parent Groups", me_scene::CanvasGroup, CanvasGroup.ignore_parent_groups),
    flag!(UiMask, "Chk_UiMaskEnabled", "Enabled", me_scene::UiMask, UiMask.enabled),
    flag!(UiMask, "Chk_UiMaskShowGraphic", "Show Mask Graphic", me_scene::UiMask, UiMask.show_mask_graphic),
    flag!(MeshRenderer, "MrEnabledToggle", "Enabled", MeshRenderer, Mesh.enabled),
    flag!(Decal, "MultiDecalEnabled", "Enabled", me_render::DecalProjector, Decal.enabled),
    flag!(MeshRenderer, "MrRecvShadowsToggle", "Receive Shadows", MeshRenderer, Mesh.receive_shadows),
    flag!(MeshRenderer, "MrDynOccToggle", "Dynamic Occlusion", MeshRenderer, Mesh.dynamic_occlusion),
    flag!(Material, "MatDoubleSidedToggle", "Double Sided", MeshRenderer, Mesh.double_sided),
    flag!(Material, "MatTransparentToggle", "Transparent", MeshRenderer, Mesh.transparent),
    flag!(DirectionalLight, "DirLightShadowsToggle", "Cast Shadows", DirectionalLight, Directional.cast_shadows),
    flag!(SpotLight, "SpotEnabledToggle", "Enabled", SpotLight, Spot.enabled),
    flag!(SpotLight, "SpotShadowsToggle", "Cast Shadows", SpotLight, Spot.cast_shadows),
    flag!(Camera, "CamActiveToggle", "Active", Camera3D, Camera.active),
    flag!(RigidBody, "MultiBodyEnabled", "Enabled", RigidBody3D, Body3D.enabled),
    flag!(RigidBody, "MultiBodyCCD", "Continuous", RigidBody3D, Body3D.ccd_enabled),
    flag!(RigidBody, "MultiBodySleep", "Allow Sleep", RigidBody3D, Body3D.can_sleep),
    flag!(RigidBody, "MultiBodyLockX", "X", RigidBody3D, Body3D.lock_rotation[0]),
    flag!(RigidBody, "MultiBodyLockY", "Y", RigidBody3D, Body3D.lock_rotation[1]),
    flag!(RigidBody, "MultiBodyLockZ", "Z", RigidBody3D, Body3D.lock_rotation[2]),
    flag!(Collider, "MultiColliderEnabled", "Enabled", Collider3D, Collider3D.enabled),
    flag!(Collider, "MultiColliderSensor", "Is Trigger", Collider3D, Collider3D.is_sensor),
    flag!(RigidBody2D, "MultiBody2DEnabled", "Simulated", RigidBody2D, Body2D.enabled),
    flag!(RigidBody2D, "MultiBody2DCCD", "Continuous", RigidBody2D, Body2D.ccd_enabled),
    flag!(RigidBody2D, "MultiBody2DSleep", "Allow Sleep", RigidBody2D, Body2D.can_sleep),
    flag!(RigidBody2D, "MultiBody2DLock", "Freeze Rotation", RigidBody2D, Body2D.lock_rotation),
    flag!(Collider2D, "MultiCollider2DEnabled", "Enabled", Collider2D, Collider2D.enabled),
    flag!(Collider2D, "MultiCollider2DSensor", "Is Trigger", Collider2D, Collider2D.is_sensor),
    flag!(AudioSource, "MultiSourceAwake", "Play On Awake", me_audio::AudioSource, AudioSource.play_on_awake),
    flag!(AudioSource, "MultiSourceLoop", "Loop", me_audio::AudioSource, AudioSource.looping),
    flag!(AudioSource, "MultiSourceSpatial", "Spatial", me_audio::AudioSource, AudioSource.spatial),
    flag!(AudioListener, "MultiListenerEnabled", "Enabled", me_audio::AudioListener, AudioListener.enabled),
    flag!(Timeline, "TlPlayToggle", "Play On Start", TimelinePlayer, Timeline.playing),
    flag!(Timeline, "TlLoopToggle", "Looping", TimelinePlayer, Timeline.looping),
];

fn toggle(flag: &Flag, state: &mut EditorState, app: &mut App) {
    let targets = state.inspected_entities();
    let checked = !targets.iter().all(|&e| (flag.read)(app, e) == Some(true));
    let mut values = Vec::with_capacity(targets.len());
    for &e in targets {
        if !crate::inspector_actions::physics::enabled(app, e, flag.kind, flag.id) { return; }
        let Some(mut value) = Value::read(app, e, flag.kind) else { return; };
        (flag.write)(&mut value, checked);
        values.push((e, value));
    }
    commit_values(state, app, flag.kind, values, "Edit");
}

pub(crate) fn multi_command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if (id.starts_with("Add2D_") || id.starts_with("AddComp_") || id.starts_with("P2Add")) && let Some(kind) = kind_for_add(id)
        && (id.starts_with("Add2D_") || matches!(kind, Kind::Standard(_) | Kind::CanvasControl(_) | Kind::CharacterController3D) || targets(state).len() > 1) {
        let entities = targets(state).to_vec();
        state.close_menus();
        add(state, app, entities, id);
        return true;
    }
    if matches!(id, "Remove2D_CanvasGroup" | "Reset2D_CanvasGroup" | "Remove2D_UiMask" | "Reset2D_UiMask") {
        state.close_menus();
        state.context_comp = Some(if id.ends_with("UiMask") { Kind::UiMask } else { Kind::CanvasGroup });
        if let Some(e) = state.inspected_entity() { context(if id.starts_with("Remove") { "CompCtx_Remove" } else { "CompCtx_Reset" }, state, app, e); }
        return true;
    }
    use crate::inspector_actions::{components, physics};
    if id == "CompCtx_PasteNew" {
        let owner = if state.open_menu == OpenMenu::AddComponent {
            crate::component_search::add_component_current(state).then(|| state.inspected_entities().last().copied()).flatten()
        } else { components::current_owner(state, app) };
        if let Some(e) = owner { context(id, state, app, e); }
        return true;
    }
    if state.inspected_entities().len() <= 1 { return false; }
    let picker = match id {
        "P2BodyKind" => Some((Kind::RigidBody2D, OpenMenu::CanvasPicker, "P2BodyKind")),
        "P2Shape" => Some((Kind::Collider2D, OpenMenu::CanvasPicker, "P2Shape")),
        "P2Direction" => Some((Kind::Collider2D, OpenMenu::CanvasPicker, "P2Direction")),
        "RbKindPickBtn" => Some((Kind::RigidBody, OpenMenu::BodyKindPick, "RbKindPickBtn")),
        "ColShapePickBtn" => Some((Kind::Collider, OpenMenu::ColliderShapePick, "ColShapePickBtn")),
        _ => None,
    };
    if let Some((kind, menu, anchor)) = picker {
        if state.inspected_entities().iter().all(|&e| editable(state, e, kind) && components::blocked(state, app, e).is_empty() && physics::enabled(app, e, kind, id)) {
            components::MenuOwner::bind_shared_picker(state, menu, anchor);
        }
        return true;
    }
    if physics::pick(state, app, id) { return true; }
    if let Some(flag) = FLAGS.iter().find(|flag| flag.id == id) {
        toggle(flag, state, app);
        return true;
    }
    if (id.starts_with("CompMenu_") || id.starts_with("Menu_") || matches!(id, "P2BodyMenu" | "P2ColliderMenu"))
        && let Some(kind) = crate::inspector_actions::comp_from_trigger(id).filter(|&k| supports(k)) {
        components::set_context(state, kind);
        state.context_anchor_id = id.into();
        state.open_menu = OpenMenu::CompContext;
        return true;
    }
    let command = match id {
        "P2RemoveBody" => { state.context_comp = Some(Kind::RigidBody2D); "CompCtx_Remove" }
        "P2RemoveCollider" => { state.context_comp = Some(Kind::Collider2D); "CompCtx_Remove" }
        "CompCtx_Reset" | "CompCtx_Paste" | "CompCtx_Copy" | "CompCtx_Remove" => id,
        "CompCtx_ResetPosition" | "CompCtx_ResetRotation" | "CompCtx_ResetScale" => id,
        _ => return false,
    };
    if let Some(e) = components::current_owner(state, app) { context(command, state, app, e); }
    true
}
