use crate::{canvas_ops, inspector_panel::prefab::prefab_ops, state::{EditorState, FocusPanel, OpenMenu, audio}};
use me_anim::TimelinePlayer;
use me_app::App;
use me_audio::{AudioListener, AudioSource};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, World, bevy_ecs::world::EntityWorldMut};
use me_physics::{Collider3D, ColliderShape3D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use me_scene::{SceneLayer, SceneName, SceneOp, SceneTag, TransactionBatch};

pub(crate) fn menu_kind(id: &str) -> Option<&'static str> {
    Some(match id {
        "CreateEmptyBtn" => "empty",
        "CreateChildBtn" => "child",
        "CreateCubeBtn" => "cube",
        "CreateSphereBtn" => "sphere",
        "CreateCapsuleBtn" => "capsule",
        "CreateCylinderBtn" => "cylinder",
        "CreatePlaneBtn" => "plane",
        "CreateQuadBtn" => "quad",
        crate::inspector_terrain_3d::CREATE_TERRAIN => "terrain",
        id if let Some(kind) = crate::inspector_wave12_actions::menu_kind(id) => kind,
        id if let Some(kind) = crate::inspector_wave13::menu_kind(id) => kind,
        "CreateDirLightBtn" => "dir_light",
        "CreateLightBtn" => "point_light",
        "CreateSpotLightBtn" => "spot_light",
        "CreateCameraBtn" => "camera",
        "CreateAudioBtn" => "audio_source",
        "CreateAudioListenerBtn" => "audio_listener",
        "CreateTimelineDirectorBtn" => "timeline_director",
        _ => return None,
    })
}

pub(crate) fn sibling_name(world: &World, siblings: &[Entity], name: &str) -> String {
    let mut used = siblings.iter().filter_map(|&e| world.get::<SceneName>(e).map(|n| n.0.clone())).collect();
    super::duplicate::unique_sibling_name(&mut used, name)
}

// Build the complete authored record before touching the live world. Replay can then
// allocate a new handle without losing a preset component or a parent link.
pub(crate) fn plan(app: &App, parent: Option<Entity>, name: &str, local: LocalTransform, populate: impl FnOnce(&mut EntityWorldMut)) -> Option<SceneOp> {
    let siblings = canvas_ops::siblings(&app.world, parent);
    let name = sibling_name(&app.world, &siblings, name);
    let index = siblings.last().map_or(0, |&e| canvas_ops::order_key(&app.world, e).0.saturating_add(1));
    let layer = parent.and_then(|e| app.world.get::<SceneLayer>(e)).map_or(0, |v| v.0);
    let mut authored = World::new();
    let mut object = authored.spawn((SceneName(name), local, SiblingIndex(index), SceneLayer(layer), SceneTag("Untagged".into())));
    populate(&mut object);
    let entity = object.id();
    let subtree = me_scene::capture_scene_subtree(&mut authored, entity)?;
    Some(SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [0.0; 3] })
}

impl EditorState {
    pub(crate) fn create_from_menu(&mut self, kind: &str, app: &mut App) {
        let parent = if kind == "child" || self.open_menu == OpenMenu::HierContext && !matches!(kind, "empty" | "timeline_director") { self.selected } else { None };
        if self.open_menu != OpenMenu::SceneContext { self.clear_scene_context(); }
        self.spawn_gameobject(kind, parent, app);
    }

    pub(crate) fn can_create_under(&mut self, app: &App, parent: Option<Entity>) -> bool {
        let Some(e) = parent else { return true; };
        if self.locked_entities.contains(&e.to_bits()) || app.world.get::<LocalTransform>(e).is_none() || app.world.get::<me_scene::TransientSceneEntity>(e).is_some() {
            self.log("WARN", "Cannot create under a locked or unavailable GameObject");
            return false;
        }
        if prefab_ops::child_locked(app, e) { prefab_ops::topology_feedback(self, e); return false; }
        true
    }

    pub(crate) fn commit_creation(&mut self, app: &mut App, batch: TransactionBatch) -> bool {
        let before = self.capture_selection();
        let Some(entity) = self.commit_tx(app, batch).and_then(|items| items.first().copied()) else { return false; };
        audio::importer::invalidate_preview(self, app);
        self.focus_panel = FocusPanel::Hierarchy;
        if let Some(parent) = app.world.get::<ParentEntity>(entity) { self.collapsed_nodes.remove(&parent.0.to_bits()); }
        self.select_entity(Some(entity), app);
        self.script_ui.reveal_hierarchy.set(Some(entity));
        self.remember_hierarchy_selection(app, before);
        true
    }

    pub fn spawn_gameobject(&mut self, kind: &str, parent: Option<Entity>, app: &mut App) {
        if kind == "terrain" {
            crate::inspector_terrain_3d::create_terrain_entity(self, app, parent);
            return;
        }
        if crate::inspector_wave12_actions::is_spawn_kind(kind) {
            crate::inspector_wave12_actions::create_entity(kind, self, app, parent);
            return;
        }
        if crate::inspector_wave13::is_spawn_kind(kind) {
            crate::inspector_wave13::create_entity(kind, self, app, parent);
            return;
        }
        if self.is_playing && matches!(kind, "child" | "dir_light" | "camera" | "timeline_director") { return; }
        if kind == "child" && parent.is_none() || !self.can_create_under(app, parent) { return; }
        let (name, mesh) = match kind {
            "empty" | "child" => ("GameObject", None),
            "sphere" => ("Sphere", Some((1, [0.92, 0.45, 0.24, 1.0], 0.5, 0.25))),
            "plane" => ("Plane", Some((2, [0.42, 0.46, 0.52, 1.0], 0.05, 0.8))),
            "capsule" => ("Capsule", Some((3, [0.40, 0.82, 0.65, 1.0], 0.2, 0.32))),
            "cylinder" => ("Cylinder", Some((4, [0.76, 0.58, 0.92, 1.0], 0.25, 0.35))),
            "quad" => ("Quad", Some((5, [0.88, 0.88, 0.92, 1.0], 0.05, 0.6))),
            "cube" => ("Cube", Some((0, [0.28, 0.62, 0.96, 1.0], 0.2, 0.35))),
            "physics_box" => ("Physics Cube", Some((0, [0.30, 0.78, 0.62, 1.0], 0.15, 0.4))),
            "light" | "point_light" => ("Point Light", None),
            "spot_light" => ("Spot Light", None),
            "dir_light" => ("Directional Light", None),
            "camera" => ("Camera", None),
            "audio_source" => ("Audio Source", None),
            "audio_listener" => ("Audio Listener", None),
            "timeline_director" => ("Timeline Director", None),
            _ => (kind, None),
        };
        let context = self.open_menu == OpenMenu::SceneContext && parent.is_none();
        let position = if parent.is_some() { Vec3::ZERO }
            else if context && let Some(point) = self.scene_context_position() {
                if self.scene_is_2d { point } else { point - Vec3::Y * mesh.map_or(0.0, |(id, ..)| me_render::builtin_mesh_aabb(id).0[1]) }
            } else if context && let Some(point) = self.scene_ctx_front { point }
            else if matches!(kind, "physics_box" | "spot_light") { Vec3::Y * 3.0 }
            else { self.cam_target };
        if context { self.clear_scene_context(); }
        if matches!(kind, "audio_source" | "audio_listener") {
            if self.is_playing || self.is_paused { return; }
            if audio::host(app).is_some() {
                audio::actions::create(self, app, name.into(), parent, (kind == "audio_source").then(audio::Source::default), position.to_array());
                return;
            }
        }
        let rotation = if kind == "spot_light" { Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2) } else { Quat::IDENTITY };
        let local = LocalTransform::from_trs(position, rotation, Vec3::ONE);
        let Some(op) = plan(app, parent, name, local, |object| {
            if let Some((mesh_id, base_color, metallic, roughness)) = mesh {
                let shape = match mesh_id {
                    1 => ColliderShape3D::Ball { radius: 0.5 },
                    3 | 4 => ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.5 },
                    _ => ColliderShape3D::Cuboid { half_extents: Vec3::from_array(me_render::builtin_mesh_aabb(mesh_id).1) },
                };
                object.insert((MeshRenderer { mesh_id, base_color, metallic, roughness, ..Default::default() }, Collider3D { shape, ..Default::default() }));
            }
            match kind {
                "light" | "point_light" => { object.insert(PointLight { color: [1.0, 0.82, 0.52], intensity: 12.0, range: 14.0 }); }
                "dir_light" => { object.insert(DirectionalLight::default()); }
                "spot_light" => { object.insert(SpotLight::default()); }
                "camera" => { object.insert(Camera3D { active: false, ..Default::default() }); }
                "audio_source" => { object.insert(AudioSource { clip: me_audio::AudioClipRef::BuiltIn("chime".into()), ..Default::default() }); }
                "audio_listener" => { object.insert(AudioListener::default()); }
                "timeline_director" => { object.insert(TimelinePlayer { duration: 5.0, looping: true, ..Default::default() }); }
                "physics_box" => { object.insert(RigidBody3D::default()); }
                _ => {}
            }
        }) else { return; };
        self.commit_creation(app, TransactionBatch { label: format!("Create {name}"), ops: vec![op] });
    }
}
