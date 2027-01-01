//! Automatic Web Player feature pruning and preset resolution.

use me_scene::SceneAsset;
use std::{collections::BTreeSet, fs, path::Path};

pub(crate) const VALID_FEATURES: &[&str] = &[
    "physics-2d",
    "physics-3d",
    "ui",
    "font",
    "font-assets",
    "audio",
    "animation",
    "navigation",
    "vfx",
    "script",
    "image-png",
    "image-jpeg",
    "image-webp",
    "image-hdr",
    "ktx2",
    "surface-shader",
    "ron-format",
    "devtools-probes",
    "png-capture",
];

pub(crate) const FULL_FEATURES: &[&str] = &[
    "physics-2d",
    "physics-3d",
    "ui",
    "font",
    "audio",
    "animation",
    "navigation",
    "vfx",
    "script",
    "image-png",
    "image-jpeg",
    "image-webp",
];

const GAME_3D_FEATURES: &[&str] = &[
    "physics-3d",
    "animation",
    "audio",
    "script",
    "vfx",
    "image-png",
    "image-jpeg",
    "image-webp",
];

const GAME_2D_FEATURES: &[&str] = &[
    "physics-2d",
    "ui",
    "font",
    "animation",
    "audio",
    "script",
    "vfx",
    "image-png",
    "image-webp",
];

const MINIMAL_SCENE_FEATURES: &[&str] = &["image-png", "image-webp"];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum EnginePreset {
    Auto,
    #[default]
    Full,
    Game3d,
    Game2d,
    MinimalScene,
    RenderCore,
}

impl EnginePreset {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "full" => Some(Self::Full),
            "game-3d" => Some(Self::Game3d),
            "game-2d" => Some(Self::Game2d),
            "minimal-scene" => Some(Self::MinimalScene),
            "render-core" => Some(Self::RenderCore),
            _ => None,
        }
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Full => "full",
            Self::Game3d => "game-3d",
            Self::Game2d => "game-2d",
            Self::MinimalScene => "minimal-scene",
            Self::RenderCore => "render-core",
        }
    }

    pub(crate) fn base_features(self) -> &'static [&'static str] {
        match self {
            Self::Auto | Self::RenderCore => &[],
            Self::Full => FULL_FEATURES,
            Self::Game3d => GAME_3D_FEATURES,
            Self::Game2d => GAME_2D_FEATURES,
            Self::MinimalScene => MINIMAL_SCENE_FEATURES,
        }
    }
}

pub(crate) fn parse_feature_csv(csv: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in csv.split(',') {
        let name = raw.trim();
        if name.is_empty() {
            continue;
        }
        if !VALID_FEATURES.contains(&name) {
            return Err(format!(
                "unknown Web engine feature {name:?} (allowed: {})",
                VALID_FEATURES.join(", ")
            ));
        }
        out.push(name.to_owned());
    }
    Ok(out)
}

pub(crate) fn resolve_features(
    preset: EnginePreset,
    explicit_features: &[String],
    without_features: &[String],
    auto_detected: &BTreeSet<String>,
) -> Vec<String> {
    let mut set: BTreeSet<String> = match preset {
        EnginePreset::Auto => auto_detected.iter().cloned().collect(),
        other => other.base_features().iter().map(|&s| s.to_owned()).collect(),
    };
    for feature in explicit_features {
        set.insert(feature.clone());
    }
    for feature in without_features {
        set.remove(feature);
        if feature == "ui" {
            set.remove("font");
        }
        if matches!(feature.as_str(), "font" | "ui") {
            set.remove("font-assets");
        }
        if feature == "image-png" {
            set.remove("png-capture");
        }
    }
    if set.contains("font-assets") {
        set.insert("font".to_owned());
    }
    if set.contains("font") {
        set.insert("ui".to_owned());
    }
    if set.contains("png-capture") {
        set.insert("image-png".to_owned());
    }
    set.into_iter().collect()
}

#[cfg(test)]
pub(crate) fn analyze_project_features<'a>(
    scenes: impl IntoIterator<Item = &'a SceneAsset>,
    scripts: impl IntoIterator<Item = &'a str>,
    images: impl IntoIterator<Item = (&'a Path, Option<&'a [u8]>)>,
    font_count: usize,
) -> BTreeSet<String> {
    let mut features = BTreeSet::new();
    analyze_scene_features(scenes, &mut features);
    analyze_script_features(scripts, &mut features);
    for (path, bytes) in images {
        analyze_image_bytes(path, bytes, &mut features);
    }
    if font_count > 0 {
        features.insert("font".to_owned());
        features.insert("ui".to_owned());
    }
    features
}

pub(crate) fn analyze_scene_features<'a>(
    scenes: impl IntoIterator<Item = &'a SceneAsset>,
    features: &mut BTreeSet<String>,
) {
    let default_p2d = me_physics::PhysicsSettings2D::default();
    let default_p3d = me_physics::PhysicsSettings3D::default();
    for scene in scenes {
        if scene.physics_2d != default_p2d {
            features.insert("physics-2d".to_owned());
        }
        if scene.physics_3d != default_p3d {
            features.insert("physics-3d".to_owned());
        }
        if scene.audio_startup_snapshot.is_some() {
            features.insert("audio".to_owned());
        }
        for row in &scene.entities {
            if row.rigid_body_2d.is_some()
                || row.collider_2d.is_some()
                || row.tilemap_collider_2d.is_some()
                || row.fixed_joint_2d.is_some()
                || row.hinge_joint_2d.is_some()
                || row.relative_joint_2d.is_some()
                || row.composite_collider_2d.is_some()
                || row.composite_member_2d.is_some()
                || row.area_directional_force_2d.is_some()
                || row.surface_effector_2d.is_some()
                || row.constant_force_2d.is_some()
                || row.buoyancy_effector_2d.is_some()
                || row.one_way_platform_2d.is_some()
            {
                features.insert("physics-2d".to_owned());
            }
            if row.rigid_body_3d.is_some()
                || row.collider_3d.is_some()
                || row.collider_geometry_3d.is_some()
                || row.character_controller_3d.is_some()
                || row.fixed_joint_3d.is_some()
                || row.hinge_joint_3d.is_some()
                || row.collider_material_3d.is_some()
                || row.ragdoll_3d.is_some()
            {
                features.insert("physics-3d".to_owned());
            }
            if row.rect_transform.is_some()
                || row.ui_canvas.is_some()
                || row.canvas_scaler.is_some()
                || row.ui_image.is_some()
                || row.ui_text.is_some()
                || row.ui_shadow.is_some()
                || row.ui_outline.is_some()
                || row.ui_button.is_some()
                || row.layout_group.is_some()
                || row.layout_element.is_some()
                || row.ui_rect_mask_2d.is_some()
                || row.ui_scroll_rect.is_some()
                || row.ui_scrollbar.is_some()
                || row.ui_input_field.is_some()
                || row.ui_navigation.is_some()
                || row.content_size_fitter.is_some()
                || row.ui_slider.is_some()
                || row.ui_toggle.is_some()
                || row.ui_toggle_group.is_some()
                || row.ui_dropdown.is_some()
                || row.ui_canvas_group.is_some()
                || row.ui_mask.is_some()
                || row.ui_text_links.is_some()
                || row.aspect_ratio_fitter.is_some()
                || row.ui_text_overflow.is_some()
                || row.localized_text.is_some()
                || row.camera_target_texture.is_some()
                || row.ui_drag_source.is_some()
                || row.ui_drop_zone.is_some()
                || row.ui_virtual_list.is_some()
                || row.ui_event_trigger.is_some()
                || row.ui_raw_image.is_some()
                || row.canvas_renderer.is_some()
            {
                features.insert("ui".to_owned());
            }
            if row.ui_text.is_some()
                || row.ui_input_field.is_some()
                || row.ui_button.is_some()
                || row.ui_dropdown.is_some()
                || row.ui_text_links.is_some()
                || row.localized_text.is_some()
            {
                features.insert("font".to_owned());
                features.insert("ui".to_owned());
            }
            if row.audio_source.is_some() || row.audio_listener.is_some() {
                features.insert("audio".to_owned());
            }
            if row.animation_player_2d.is_some()
                || row.skinned_mesh_3d.is_some()
                || row.sprite_skin_2d.is_some()
                || row.shared_sprite_skeleton_2d.is_some()
                || row.sprite_ik_2d.is_some()
                || row.timeline_player.is_some()
                || row.animator_controller.is_some()
                || row.ragdoll_3d.is_some()
            {
                features.insert("animation".to_owned());
            }
            if row.navmesh_surface_3d.is_some()
                || row.nav_agent_3d.is_some()
                || row.navmesh_link_3d.is_some()
                || row.navmesh_obstacle_3d.is_some()
            {
                features.insert("navigation".to_owned());
            }
            if let Some(p2d) = &row.particle_system_2d {
                features.insert("vfx".to_owned());
                if p2d.collision.enabled {
                    features.insert("physics-2d".to_owned());
                }
            }
            if row.particle_system_3d.is_some() {
                features.insert("vfx".to_owned());
                if row.particle_modules_3d.as_ref().is_some_and(|modules| modules.collision.enabled) {
                    features.insert("physics-3d".to_owned());
                }
            }
            if !row.scripts.is_empty() {
                features.insert("script".to_owned());
            }
        }
    }
}

const SCRIPT_PHYSICS_2D_TOKENS: &[&str] = &[
    "physics2d",
    "getBodyVelocity2D",
    "setBodyVelocity2D",
    "setBodyFrozen2D",
    "getBodyMassProperties2D",
    "getContacts2D",
    "getBodyPointVelocity2D",
    "getBodyRelativePointVelocity2D",
    "boxCast2D",
    "overlapCapsule2D",
    "capsuleCast2D",
    "overlapPoint2D",
    "colliderDistanceRef2D",
    "colliderDistance2D",
    "getFixedJoint2D",
    "getHingeJoint2D",
    "setFixedJointEnabled",
    "setFixedJointConnectedBody",
    "setHingeJointEnabled",
    "setHingeJointLimits",
    "setHingeJointMotor",
    "isGrounded2D",
    "allowOneWayPassThrough",
    "clearOneWayPassThrough",
];

const SCRIPT_PHYSICS_3D_TOKENS: &[&str] = &[
    "physics3d",
    "raycast3D",
    "shapeCast3D",
    "overlapShape3D",
    "moveCharacter3D",
    "getCharacterMovement3D",
    "getCollisionMask3D",
    "setCollisionMask3D",
    "getFixedJoint3D",
    "getHingeJoint3D",
    "setFixedJoint3D",
    "setHingeJoint3D",
    "physicsEvents3D",
];

const SCRIPT_AUDIO_TOKENS: &[&str] = &[
    ".audio.",
    "playOneShot2D",
    "playVoice2D",
    "loopVoice2D",
    "getClipDuration2D",
    "getGroupVolume",
    "setGroupVolume",
    "isGroupMuted",
    "setGroupMuted",
    "getActiveSnapshot",
    "isSnapshotTransitioning",
    "transitionToSnapshot",
    "getSourceOutputGroup",
    "setSourceOutputGroup",
];

const SCRIPT_NAVIGATION_TOKENS: &[&str] = &[
    "findPath3D",
    "getAgentStatus",
    "setDestination",
    "stopAgent",
    "setNavObstacleCarving",
];

const SCRIPT_UI_TOKENS: &[&str] = &[
    "raycastCanvasAll",
    "forceUpdateCanvases",
    "getScrollRectNormalizedPosition",
    "setScrollRectNormalizedPosition",
    "getCanvasLayoutRect",
    "screenPointToLocalPointInRectangle",
    "rectangleContainsScreenPoint",
    "getSliderValue",
    "setSliderValue",
    "getToggleOn",
    "setToggleOn",
    "getDropdownValue",
    "setDropdownValue",
    "setDropdownOptions",
    "getImageFill",
    "setImageFill",
    "setImageColor",
    "setImageSprite",
    "getCanvasGroup",
    "setCanvasGroup",
    "setCanvasInputEnabled",
    "setCanvasModal",
    "setCanvasFocus",
    "consumeCanvasInput",
    "setButtonInteractable",
    "getDragSource",
    "getDropZone",
    "setDragChannel",
    "setDropZone",
    "virtualList",
    "setGridColumns",
    "setGridSpacing",
    "getAnchoredPosition",
    "setAnchoredPosition",
    "getFixedRect",
    "setFixedRect",
    "getRectRotation",
    "setRectRotation",
];

const SCRIPT_FONT_TOKENS: &[&str] = &["getText", "setText", "setTextColor", "uiText."];

const SCRIPT_VFX_TOKENS: &[&str] = &[
    "emitParticles2D",
    "getParticleState2D",
    "playParticles3D",
    "stopParticles3D",
];

const SCRIPT_RAGDOLL_TOKENS: &[&str] = &["enableRagdoll", "disableRagdoll", "applyRagdollImpulse"];

const SCRIPT_ANIMATION_TOKENS: &[&str] = &[
    "setAnimator",
    "fireAnimatorTrigger",
    "resetAnimatorTrigger",
    "setAnimationPaused",
    "replayAnimation",
];

pub(crate) fn analyze_script_features<'a>(
    sources: impl IntoIterator<Item = &'a str>,
    features: &mut BTreeSet<String>,
) {
    let mut saw_script = false;
    for source in sources {
        saw_script = true;
        if contains_any(source, SCRIPT_PHYSICS_2D_TOKENS) {
            features.insert("physics-2d".to_owned());
        }
        if contains_any(source, SCRIPT_PHYSICS_3D_TOKENS) {
            features.insert("physics-3d".to_owned());
        }
        if contains_any(source, SCRIPT_RAGDOLL_TOKENS) {
            features.insert("physics-3d".to_owned());
            features.insert("animation".to_owned());
        }
        if contains_any(source, SCRIPT_AUDIO_TOKENS) {
            features.insert("audio".to_owned());
        }
        if contains_any(source, SCRIPT_NAVIGATION_TOKENS) {
            features.insert("navigation".to_owned());
        }
        if contains_any(source, SCRIPT_UI_TOKENS) {
            features.insert("ui".to_owned());
        }
        if contains_any(source, SCRIPT_FONT_TOKENS) {
            features.insert("font".to_owned());
            features.insert("ui".to_owned());
        }
        if contains_any(source, SCRIPT_VFX_TOKENS) {
            features.insert("vfx".to_owned());
        }
        if contains_any(source, SCRIPT_ANIMATION_TOKENS) {
            features.insert("animation".to_owned());
        }
    }
    if saw_script {
        features.insert("script".to_owned());
    }
}

pub(crate) fn analyze_image_bytes(path: &Path, bytes: Option<&[u8]>, features: &mut BTreeSet<String>) {
    if let Some(head) = bytes {
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            features.insert("image-png".to_owned());
            return;
        }
        if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            features.insert("image-jpeg".to_owned());
            return;
        }
        if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
            features.insert("image-webp".to_owned());
            return;
        }
        if head.starts_with(b"#?RADIANCE") || head.starts_with(b"#?RGBE") {
            features.insert("image-hdr".to_owned());
            return;
        }
    }
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return;
    };
    match ext.to_ascii_lowercase().as_str() {
        "png" => {
            features.insert("image-png".to_owned());
        }
        "jpg" | "jpeg" => {
            features.insert("image-jpeg".to_owned());
        }
        "webp" => {
            features.insert("image-webp".to_owned());
        }
        "hdr" => {
            features.insert("image-hdr".to_owned());
        }
        _ => {}
    }
}

/// Scans a staged Web package directory (excluding `pkg/`) for loose images and scripts.
pub(crate) fn analyze_staged_features<'a>(
    stage: &Path,
    scenes: impl IntoIterator<Item = &'a SceneAsset>,
    font_count: usize,
) -> Result<BTreeSet<String>, String> {
    let mut features = BTreeSet::new();
    analyze_scene_features(scenes, &mut features);
    if font_count > 0 {
        features.insert("font".to_owned());
        features.insert("ui".to_owned());
    }
    scan_stage_dir(stage, stage, &mut features)?;
    Ok(features)
}

fn scan_stage_dir(root: &Path, dir: &Path, features: &mut BTreeSet<String>) -> Result<(), String> {
    use std::io::Read;
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            if path.strip_prefix(root).ok().is_some_and(|rel| rel == Path::new("pkg")) {
                continue;
            }
            scan_stage_dir(root, &path, features)?;
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "js" | "mjs") {
                if path.file_name().and_then(|n| n.to_str()) == Some("mengine-web-host.js") {
                    continue;
                }
                let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                analyze_script_features([text.as_str()], features);
            } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "hdr") {
                let mut head = [0u8; 16];
                let n = fs::File::open(&path)
                    .and_then(|mut f| f.read(&mut head))
                    .map_err(|e| e.to_string())?;
                analyze_image_bytes(&path, Some(&head[..n]), features);
            }
        }
    }
    Ok(())
}

fn contains_any(haystack: &str, tokens: &[&str]) -> bool {
    tokens.iter().any(|token| haystack.contains(token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::EntityRecord;

    fn empty_entity(id: u64) -> EntityRecord {
        let mut world = me_ecs::World::new();
        world.spawn((
            me_ecs::SceneRecordId(id),
            me_scene::SceneName(format!("E{id}")),
            me_ecs::LocalTransform::default(),
        ));
        let mut scene = me_scene::capture_scene_document(&mut world, "tmp");
        let mut record = scene.entities.pop().expect("entity record");
        record.stable_id = id;
        record
    }

    fn empty_scene() -> SceneAsset {
        me_scene::capture_scene_document(&mut me_ecs::World::new(), "Empty")
    }

    #[test]
    fn preset_parsing_and_feature_validation() {
        for (input, expected) in [
            ("auto", EnginePreset::Auto),
            ("full", EnginePreset::Full),
            ("game-3d", EnginePreset::Game3d),
            ("game-2d", EnginePreset::Game2d),
            ("minimal-scene", EnginePreset::MinimalScene),
            ("render-core", EnginePreset::RenderCore),
            ("GAME-3D", EnginePreset::Game3d),
        ] {
            let parsed = EnginePreset::parse(input).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(EnginePreset::parse(parsed.slug()), Some(expected));
        }
        assert!(EnginePreset::parse("unknown").is_none());

        assert_eq!(
            parse_feature_csv("audio, ui , image-png, font-assets,").unwrap(),
            vec!["audio", "ui", "image-png", "font-assets"]
        );
        assert!(parse_feature_csv("audio,nonexistent").is_err());
    }

    #[test]
    fn resolve_font_assets_dependencies_and_exclusions() {
        let auto = BTreeSet::new();
        let explicit = ["font-assets".into()];
        assert_eq!(resolve_features(EnginePreset::Auto, &explicit, &[], &auto), ["font", "font-assets", "ui"]);
        for excluded in ["font-assets", "font", "ui"] {
            assert!(resolve_features(EnginePreset::Auto, &explicit, &[excluded.into()], &auto).is_empty());
        }
        assert_eq!(resolve_features(EnginePreset::Auto, &["font".into(), "font-assets".into()], &["font-assets".into()], &auto), ["font", "ui"]);
    }

    #[test]
    fn resolve_features_applies_explicit_without_and_implications() {
        let auto: BTreeSet<String> = ["physics-2d", "image-png"].into_iter().map(str::to_owned).collect();
        assert_eq!(
            resolve_features(EnginePreset::Auto, &["font".into()], &[], &auto),
            vec!["font", "image-png", "physics-2d", "ui"]
        );
        assert_eq!(
            resolve_features(EnginePreset::Game2d, &["image-hdr".into()], &["ui".into(), "audio".into()], &auto),
            vec!["animation", "image-hdr", "image-png", "image-webp", "physics-2d", "script", "vfx"]
        );
        assert_eq!(
            resolve_features(EnginePreset::MinimalScene, &["png-capture".into()], &["image-png".into()], &auto),
            vec!["image-webp"]
        );
        assert!(resolve_features(EnginePreset::RenderCore, &[], &[], &auto).is_empty());
    }

    #[test]
    fn analyze_empty_scene_stays_empty() {
        let scene = empty_scene();
        let detected = analyze_project_features([&scene], [], [], 0);
        assert!(detected.is_empty(), "{detected:?}");
    }

    #[test]
    fn analyze_scene_components_and_particle_2d_collision() {
        let mut scene = empty_scene();
        scene.physics_3d.gravity = [0.0, -20.0, 0.0];
        let mut rec = empty_entity(1);
        let mut p2d = me_scene::SerializedParticleSystem2D::default();
        p2d.collision.enabled = true;
        rec.particle_system_2d = Some(p2d);
        rec.audio_source = Some(Default::default());
        rec.nav_agent_3d = Some(Default::default());
        rec.animation_player_2d = Some(Default::default());
        scene.entities.push(rec);

        let detected = analyze_project_features([&scene], [], [], 0);
        for expected in ["physics-2d", "physics-3d", "vfx", "audio", "navigation", "animation"] {
            assert!(detected.contains(expected), "missing {expected} in {detected:?}");
        }
        assert!(!detected.contains("ui"));
        assert!(!detected.contains("script"));
    }

    #[test]
    fn web_auto_retains_authored_navmesh_obstacles() {
        let mut scene = empty_scene();
        let mut row = empty_entity(1);
        row.navmesh_obstacle_3d = Some(Default::default());
        scene.entities.push(row);
        let detected = analyze_project_features([&scene], [], [], 0);
        assert!(detected.contains("navigation"), "{detected:?}");
    }

    #[test]
    fn web_auto_retains_3d_queries_and_character_movement() {
        let mut scene = empty_scene();
        for call in ["ctx.shapeCast3D()", "ctx.overlapShape3D()", "ctx.moveCharacter3D()", "ctx.getCharacterMovement3D()"] {
            let features = analyze_project_features([&scene], [call], [], 0);
            assert!(features.contains("script") && features.contains("physics-3d"), "{call}: {features:?}");
            assert!(!features.contains("physics-2d"));
        }
        let mut character = empty_entity(1);
        character.character_controller_3d = Some(Default::default());
        scene.entities.push(character);
        assert!(analyze_project_features([&scene], [], [], 0).contains("physics-3d"));
    }

    #[test]
    fn web_auto_retains_ragdoll_scene_and_script_features() {
        let mut scene = empty_scene();
        for method in SCRIPT_RAGDOLL_TOKENS {
            let call = format!("ctx.{method}();");
            let features = analyze_project_features([&scene], [call.as_str()], [], 0);
            assert!(["script", "physics-3d", "animation"].iter().all(|&feature| features.contains(feature)), "{method}: {features:?}");
        }
        let mut row = empty_entity(1);
        row.ragdoll_3d = Some(Default::default());
        scene.entities.push(row);
        let features = analyze_project_features([&scene], [], [], 0);
        assert_eq!(features, ["physics-3d".to_owned(), "animation".to_owned()].into_iter().collect());
    }

    #[test]
    fn web_auto_retains_mixer_calls_through_a_local_binding() {
        let scene = empty_scene();
        for method in ["getGroupVolume", "setGroupVolume", "isGroupMuted", "setGroupMuted", "getActiveSnapshot", "getActiveSnapshotId",
            "isSnapshotTransitioning", "transitionToSnapshot", "getSourceOutputGroup", "setSourceOutputGroup"] {
            let script = format!("const mixer = ctx.audio; mixer.{method}();");
            let features = analyze_project_features([&scene], [script.as_str()], [], 0);
            assert!(features.contains("script") && features.contains("audio"), "{method}: {features:?}");
        }
    }

    #[test]
    fn analyze_scripts_and_image_magic_and_fonts() {
        let scene = empty_scene();
        let scripts = [
            "ctx.raycast3D([0,0,0],[0,-1,0],10); ctx.audio.playOneShot2D(a, 1);",
            "ctx.setDestination(e, [1,0,2]); ctx.setText(lbl, 'ok'); ctx.emitParticles2D(p, 4);",
            "ctx.physics2d.allowOneWayPassThrough(a, b, 0.2);",
        ];
        let png_head: &[u8] = b"\x89PNG\r\n\x1a\nxxxx";
        let jpg_head: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];
        let webp_head: &[u8] = b"RIFF1234WEBP";
        let hdr_head: &[u8] = b"#?RADIANCE\n";
        let images = [
            (Path::new("a.bin"), Some(png_head)),
            (Path::new("b.bin"), Some(jpg_head)),
            (Path::new("c.bin"), Some(webp_head)),
            (Path::new("d.hdr"), Some(hdr_head)),
            (Path::new("e.png"), None),
        ];
        let detected = analyze_project_features([&scene], scripts, images, 1);
        for expected in [
            "script",
            "physics-2d",
            "physics-3d",
            "audio",
            "navigation",
            "ui",
            "font",
            "vfx",
            "image-png",
            "image-jpeg",
            "image-webp",
            "image-hdr",
        ] {
            assert!(detected.contains(expected), "missing {expected} in {detected:?}");
        }
    }
}
