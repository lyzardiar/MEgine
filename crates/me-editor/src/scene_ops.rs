//! Scene CRUD, Play/Pause/Step simulation control, GameObject spawning, and Component ops
//! for `EditorState`. Kept separate from `state.rs` so both modules stay compact and readable.

use crate::asset_import;
use crate::state::{EditorState, FocusedInput, ViewportTab};
use me_anim::TimelinePlayer;
use me_app::{App, Time};
use me_audio::{AudioListener, AudioSource};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsWorld2D, PhysicsWorld3D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{
    capture_scene_snapshot, restore_scene_snapshot, save_scene_ron, SceneActive, SceneName,
    SceneOp, TransactionBatch, TransactionLog,
};

impl EditorState {
    pub fn select_by_name(&mut self, app: &mut App, target: &str) {
        let mut q = app.world.query::<(Entity, &SceneName)>();
        if let Some((e, _)) = q.iter(&app.world).find(|(_, n)| n.0 == target) {
            self.select_entity(Some(e), app);
        }
    }

    pub fn reset_default_scene(&mut self, app: &mut App) {
        if self.is_playing {
            self.exit_play_mode(app);
        }
        let existing: Vec<Entity> = app
            .world
            .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
            .iter(&app.world)
            .collect();
        for e in existing {
            let _ = app.world.despawn(e);
        }
        reset_physics_worlds(app);
        asset_import::populate_default_scene(app);
        self.active_scene_name = "Main.mscene.ron".into();
        self.scene_dirty = false;
        self.cam_target = Vec3::new(-0.3, 0.7, 0.0);
        self.cam_yaw = 0.30;
        self.cam_pitch = -0.32;
        self.cam_distance = 5.8;
        self.apply_camera_to_world(app);
        self.select_by_name(app, "HeroSphere");
        self.log("INFO", "Created new default studio scene");
    }

    pub fn enter_play_mode(&mut self, app: &mut App) -> f64 {
        if self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        self.edit_snapshot = Some(capture_scene_snapshot(&mut app.world, "EditWorldBackup"));
        self.pre_play_viewport_tab = self.viewport_tab;
        self.viewport_tab = ViewportTab::Game;
        self.is_playing = true;
        self.is_paused = false;
        self.play_step_count = 0;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Entered Play Mode (snapshot {ms:.2} ms)"));
        ms
    }

    pub fn toggle_pause(&mut self) {
        self.is_paused = !self.is_paused;
        self.log(
            "INFO",
            if self.is_paused {
                "Simulation paused"
            } else {
                "Simulation resumed"
            },
        );
    }

    /// Unity `Step` button: enters Play Mode (paused) if stopped, then advances exactly 1 fixed step.
    pub fn step_play_frame(&mut self, app: &mut App) {
        if !self.is_playing {
            self.enter_play_mode(app);
        }
        self.is_paused = true;
        let step_dt = app.world.resource::<Time>().fixed_dt.max(1.0 / 120.0);
        app.tick(step_dt);
        self.play_step_count += 1;
        self.log(
            "INFO",
            format!("Stepped 1 frame ({:.2} ms, step #{})", step_dt * 1000.0, self.play_step_count),
        );
    }

    pub fn exit_play_mode(&mut self, app: &mut App) -> f64 {
        if !self.is_playing {
            return 0.0;
        }
        let t0 = std::time::Instant::now();
        if let Some(snap) = self.edit_snapshot.take() {
            let _ = restore_scene_snapshot(&mut app.world, &snap);
        }
        reset_physics_worlds(app);
        self.is_playing = false;
        self.is_paused = false;
        self.viewport_tab = self.pre_play_viewport_tab;
        self.selected = None;
        app.tick_edit_only();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.log("INFO", format!("Exited Play Mode & restored ({ms:.2} ms)"));
        ms
    }

    pub fn commit_tx(&mut self, app: &mut App, batch: TransactionBatch) -> Option<Vec<Entity>> {
        let label = batch.label.clone();
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.apply(&mut app.world, batch);
        app.world.insert_resource(log);
        match res {
            Ok((tx_id, spawned)) => {
                self.scene_dirty = true;
                app.tick_edit_only();
                self.log("INFO", format!("Applied `{label}` (tx #{tx_id})"));
                Some(spawned)
            }
            Err(err) => {
                self.log("ERR", format!("Tx `{label}` failed: {err}"));
                None
            }
        }
    }

    pub fn undo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.undo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            self.scene_dirty = true;
            app.tick_edit_only();
            self.log("INFO", format!("Undo `{label}`"));
        }
        res
    }

    pub fn redo(&mut self, app: &mut App) -> Option<String> {
        let mut log = app.world.remove_resource::<TransactionLog>()?;
        let res = log.redo(&mut app.world).ok();
        app.world.insert_resource(log);
        if let Some(ref label) = res {
            self.scene_dirty = true;
            app.tick_edit_only();
            self.log("INFO", format!("Redo `{label}`"));
        }
        res
    }

    /// Unity-complete GameObject factory: Empty, Child, 3D Primitives, Lights, Camera, Audio, Physics Box.
    pub fn spawn_gameobject(&mut self, kind: &str, parent: Option<Entity>, app: &mut App) {
        let count = app.world.entities().len();
        let offset_x = ((count % 5) as f32 - 2.0) * 1.1;
        let translation = if parent.is_some() {
            [0.0, 0.5, 0.0]
        } else {
            [offset_x, if kind == "physics_box" { 3.0 } else { 1.0 }, 0.0]
        };
        let (name, mesh, point_light) = match kind {
            "empty" | "child" => (format!("GameObject_{count}"), None, None),
            "sphere" => (format!("Sphere_{count}"), Some((1, [0.92, 0.45, 0.24, 1.0], 0.5, 0.25, 0)), None),
            "plane" => (format!("Plane_{count}"), Some((2, [0.42, 0.46, 0.52, 1.0], 0.05, 0.8, 0)), None),
            "light" | "point_light" => (format!("PointLight_{count}"), None, Some(([1.0, 0.82, 0.52], 12.0, 14.0))),
            "dir_light" => (format!("DirectionalLight_{count}"), None, None),
            "camera" => (format!("Camera_{count}"), None, None),
            "audio_source" => (format!("AudioSource_{count}"), None, None),
            "physics_box" => (format!("PhysicsCube_{count}"), Some((0, [0.30, 0.78, 0.62, 1.0], 0.15, 0.4, 0)), None),
            _ => (format!("Cube_{count}"), Some((0, [0.28, 0.62, 0.96, 1.0], 0.2, 0.35, 0)), None),
        };
        let batch = TransactionBatch {
            label: format!("create_{kind}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "EditorCreated".into(),
                translation,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&e) = spawned.first()
        {
            if let Some(p) = parent {
                let reparent = TransactionBatch {
                    label: "set_parent".into(),
                    ops: vec![SceneOp::SetParent {
                        entity_bits: e.to_bits(),
                        parent_bits: Some(p.to_bits()),
                    }],
                };
                let _ = self.commit_tx(app, reparent);
            }
            match kind {
                "dir_light" => {
                    app.world.entity_mut(e).insert(DirectionalLight::default());
                }
                "camera" => {
                    app.world.entity_mut(e).insert(Camera3D { active: false, ..Default::default() });
                }
                "audio_source" => {
                    app.world.entity_mut(e).insert(AudioSource { clip_id: "chime".into(), ..Default::default() });
                }
                "physics_box" => {
                    app.world.entity_mut(e).insert((RigidBody3D::default(), Collider3D::default()));
                }
                _ => {}
            }
            app.tick_edit_only();
            self.select_entity(Some(e), app);
        }
    }

    pub fn unparent_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        if app.world.get::<ParentEntity>(e).is_none() {
            return;
        }
        self.reparent_entity(e, None, app);
    }

    pub fn reparent_entity(&mut self, child: Entity, new_parent: Option<Entity>, app: &mut App) {
        if new_parent == Some(child) {
            return;
        }
        let batch = TransactionBatch {
            label: if new_parent.is_some() { "reparent".into() } else { "unparent".into() },
            ops: vec![SceneOp::SetParent {
                entity_bits: child.to_bits(),
                parent_bits: new_parent.map(|p| p.to_bits()),
            }],
        };
        if self.commit_tx(app, batch).is_some()
            && let Some(p) = new_parent
        {
            self.collapsed_nodes.remove(&p.to_bits());
        }
    }

    /// True if `e` and all its ancestors are active (Unity `activeInHierarchy`).
    pub fn is_entity_active(app: &App, e: Entity) -> bool {
        let mut cur = Some(e);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if app.world.get::<SceneActive>(id).is_some_and(|a| !a.0) {
                return false;
            }
            cur = app.world.get::<ParentEntity>(id).map(|p| p.0);
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        true
    }

    pub fn toggle_active_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let next = !app.world.get::<SceneActive>(e).map(|a| a.0).unwrap_or(true);
        app.world.entity_mut(e).insert(SceneActive(next));
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", if next { "Activated GameObject" } else { "Deactivated GameObject" });
    }

    pub fn begin_rename_selected(&mut self, app: &App) {
        let Some(e) = self.selected else { return };
        let cur = app
            .world
            .get::<SceneName>(e)
            .map(|n| n.0.clone())
            .unwrap_or_else(|| format!("Entity#{}", e.index()));
        self.rename_entity = Some(e);
        self.rename_draft = cur;
        self.focused_input = FocusedInput::HierarchyRename;
    }

    pub fn commit_rename(&mut self, app: &mut App) {
        let Some(e) = self.rename_entity.take() else { return };
        let new_name = self.rename_draft.trim().to_owned();
        self.focused_input = FocusedInput::None;
        if new_name.is_empty() {
            return;
        }
        let batch = TransactionBatch {
            label: "rename_entity".into(),
            ops: vec![SceneOp::SetName {
                entity_bits: e.to_bits(),
                name: new_name,
            }],
        };
        let _ = self.commit_tx(app, batch);
    }

    pub fn step_hierarchy_selection(&mut self, delta: i32, app: &App) {
        let order = self.visible_hier_order.borrow().clone();
        if order.is_empty() {
            return;
        }
        let next = match self.selected.and_then(|s| order.iter().position(|&e| e == s)) {
            Some(idx) => {
                let target = (idx as i32 + delta).clamp(0, order.len() as i32 - 1) as usize;
                order[target]
            }
            None => order[0],
        };
        self.select_entity(Some(next), app);
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        let Some(tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        let name = app
            .world
            .get::<SceneName>(e)
            .map(|n| format!("{}_Copy", n.0))
            .unwrap_or_else(|| "Entity_Copy".into());
        let mesh = app.world.get::<MeshRenderer>(e).map(|m| (m.mesh_id, m.base_color, m.metallic, m.roughness, m.shading_model));
        let point_light = app.world.get::<PointLight>(e).map(|l| (l.color, l.intensity, l.range));
        let batch = TransactionBatch {
            label: format!("duplicate_{name}"),
            ops: vec![SceneOp::Spawn {
                name,
                tag: "Duplicate".into(),
                translation: [tr.translation[0] + 1.2, tr.translation[1], tr.translation[2]],
                rotation: tr.rotation,
                scale: tr.scale,
                mesh,
                point_light,
            }],
        };
        if let Some(spawned) = self.commit_tx(app, batch)
            && let Some(&ne) = spawned.first()
        {
            self.select_entity(Some(ne), app);
        }
    }

    pub fn delete_selected(&mut self, app: &mut App) {
        let Some(e) = self.selected else { return };
        if app.world.get::<Camera3D>(e).is_some() {
            self.log("WARN", "Cannot delete active MainCamera");
            return;
        }
        let batch = TransactionBatch {
            label: "delete_entity".into(),
            ops: vec![SceneOp::Despawn { entity_bits: e.to_bits() }],
        };
        if self.commit_tx(app, batch).is_some() {
            self.selected = None;
        }
    }

    pub fn edit_selected_transform(&mut self, app: &mut App, mut f: impl FnMut(&mut LocalTransform), label: &str) {
        let Some(e) = self.selected else { return };
        let Some(mut tr) = app.world.get::<LocalTransform>(e).copied() else { return };
        f(&mut tr);
        let batch = TransactionBatch {
            label: label.into(),
            ops: vec![SceneOp::SetTransform {
                entity_bits: e.to_bits(),
                translation: tr.translation,
                rotation: tr.rotation,
                scale: tr.scale,
            }],
        };
        let _ = self.commit_tx(app, batch);
    }

    pub fn edit_selected_mesh(&mut self, app: &mut App, f: impl FnOnce(&mut MeshRenderer)) {
        let Some(e) = self.selected else { return };
        if let Some(mut mr) = app.world.get_mut::<MeshRenderer>(e) {
            f(&mut mr);
            self.scene_dirty = true;
            app.tick_edit_only();
        }
    }

    pub fn edit_selected_light(&mut self, app: &mut App, intensity: f32) {
        let Some(e) = self.selected else { return };
        if let Some(mut dl) = app.world.get_mut::<DirectionalLight>(e) {
            dl.intensity = intensity;
            self.scene_dirty = true;
            app.tick_edit_only();
        } else if let Some(mut pl) = app.world.get_mut::<PointLight>(e) {
            pl.intensity = intensity;
            self.scene_dirty = true;
            app.tick_edit_only();
        }
    }

    /// Add any real MEngine component (`me-render`, `me-physics`, `me-audio`, `me-anim`) to selected entity.
    pub fn add_component_selected(&mut self, app: &mut App, kind: &str) {
        let Some(e) = self.selected else {
            self.log("WARN", "Select a GameObject first before adding a Component");
            return;
        };
        let mut em = app.world.entity_mut(e);
        let label = match kind {
            "mesh" => {
                em.insert(MeshRenderer::default());
                "MeshRenderer"
            }
            "camera" => {
                em.insert(Camera3D { active: false, ..Default::default() });
                "Camera"
            }
            "dir_light" => {
                em.insert(DirectionalLight::default());
                "DirectionalLight"
            }
            "light" | "point_light" => {
                em.insert(PointLight::default());
                "PointLight"
            }
            "rigidbody" => {
                em.insert(RigidBody3D::default());
                "RigidBody3D"
            }
            "rigidbody_static" => {
                em.insert(RigidBody3D { kind: BodyKind::Fixed, ..Default::default() });
                "RigidBody3D (Static)"
            }
            "collider_box" => {
                em.insert(Collider3D::default());
                "BoxCollider3D"
            }
            "collider_sphere" => {
                em.insert(Collider3D { shape: ColliderShape3D::Ball { radius: 0.5 }, ..Default::default() });
                "SphereCollider3D"
            }
            "collider_capsule" => {
                em.insert(Collider3D {
                    shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.35 },
                    ..Default::default()
                });
                "CapsuleCollider3D"
            }
            "audio_source" => {
                em.insert(AudioSource { clip_id: "chime".into(), ..Default::default() });
                "AudioSource"
            }
            "audio_listener" => {
                em.insert(AudioListener);
                "AudioListener"
            }
            "timeline" => {
                em.insert(TimelinePlayer { duration: 4.0, looping: true, ..Default::default() });
                "TimelinePlayer"
            }
            _ => return,
        };
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", format!("Added {label} component"));
    }

    pub fn save_current_scene(&mut self, app: &mut App) {
        let path = self.project_root.join("tmp/docs-artifacts/editor_saved.mscene.ron");
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let snap = capture_scene_snapshot(&mut app.world, "EditorScene");
        match save_scene_ron(&path, &snap) {
            Ok(()) => {
                self.scene_dirty = false;
                self.log("INFO", format!("Saved scene -> {}", path.display()));
            }
            Err(e) => self.log("ERR", format!("Save failed: {e}")),
        }
    }

    pub fn load_suntemple_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(r) = renderer else { return };
        match asset_import::load_suntemple_scene(&self.project_root, app, r) {
            Ok(b) => {
                self.active_scene_name = "SunTemple.scene".into();
                self.scene_dirty = false;
                self.cam_target = b.center;
                self.cam_yaw = 0.0;
                self.cam_pitch = -0.18;
                self.cam_distance = b.extent * 0.42;
                self.apply_camera_to_world(app);
                self.select_by_name(app, "SunTemple_02");
                self.log("INFO", format!("Scene 'SunTemple' loaded ({} meshes, {} tris)", b.count, b.total_tris));
            }
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn create_asset_file(&mut self, kind: &str) {
        let base = self.current_dir.clone();
        let (stem, ext, content) = match kind {
            "folder" => {
                let mut idx = 1usize;
                loop {
                    let candidate = base.join(if idx == 1 { "NewFolder".into() } else { format!("NewFolder_{idx}") });
                    if !candidate.exists() {
                        match std::fs::create_dir_all(&candidate) {
                            Ok(()) => {
                                self.refresh_assets();
                                self.open_folder(candidate);
                                self.log("INFO", "Created new folder in Project");
                            }
                            Err(e) => self.log("ERR", format!("Create folder failed: {e}")),
                        }
                        return;
                    }
                    idx += 1;
                }
            }
            "scene" => ("NewScene", "mscene.ron", "(\n    schema_version: 2,\n    name: \"NewScene\",\n    entities: [],\n)\n"),
            "material" => ("NewMaterial", "mat.ron", "(\n    base_color: (0.85, 0.85, 0.88, 1.0),\n    metallic: 0.1,\n    roughness: 0.45,\n    shading_model: 0,\n)\n"),
            "script" => ("NewBehaviour", "js", "// MEngine QuickJS script\nglobalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {\n    return 0;\n};\n"),
            _ => return,
        };
        let mut idx = 1usize;
        loop {
            let fname = if idx == 1 {
                format!("{stem}.{ext}")
            } else {
                format!("{stem}_{idx}.{ext}")
            };
            let candidate = base.join(&fname);
            if !candidate.exists() {
                match std::fs::write(&candidate, content) {
                    Ok(()) => {
                        self.refresh_assets();
                        self.selected_asset = Some(candidate);
                        self.log("INFO", format!("Created asset '{fname}'"));
                    }
                    Err(e) => self.log("ERR", format!("Create asset failed: {e}")),
                }
                return;
            }
            idx += 1;
        }
    }

    pub fn show_in_explorer(&mut self) {
        let target = self
            .selected_asset
            .clone()
            .unwrap_or_else(|| self.current_dir.clone());
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{}", target.display()))
                .spawn();
        }
        self.log("INFO", format!("Revealed in Explorer: {}", self.rel_path(&target)));
    }
}

fn reset_physics_worlds(app: &mut App) {
    let gravity = app
        .world
        .get_resource::<PhysicsWorld3D>()
        .map(|p| p.gravity)
        .unwrap_or(Vec3::new(0.0, -9.81, 0.0));
    let pw3 = PhysicsWorld3D { gravity, ..Default::default() };
    app.world.insert_resource(pw3);
    app.world.insert_resource(PhysicsWorld2D::default());
}
