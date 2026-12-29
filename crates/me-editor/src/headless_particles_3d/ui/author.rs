use super::{Driver, Editor, Result, Value, center, hit, rect, require};
use me_asset::{AssetMeta, ImporterKind, ModelAssetIndex, SpriteAssetIndex};
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleShape3D, ParticleSimulationSpace, ParticleSystem3D, SerializedParticleModules3D};
use serde_json::json;
use std::{fs, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

pub(super) const PREVIEW: &str = "Particle3DPreviewKind";
pub(super) const PREVIEW_2D: &str = "CanvasPick_Particle3DPreviewKind_0";
pub(super) const PREVIEW_3D: &str = "CanvasPick_Particle3DPreviewKind_1";
pub(super) const LAYOUT_FIELDS: [&str; 11] = [
    "Particle3DField_duration", "Particle3DField_seed", "Particle3DShape", "Particle3DSpace",
    "Particle3DField_direction[0]", "Particle3DField_direction[1]", "Particle3DField_direction[2]", "Particle3DField_spread_degrees",
    "Particle3DField_gravity[0]", "Particle3DField_gravity[1]", "Particle3DField_gravity[2]",
];
const ENTITY: &str = "GameCamera";
const SCENE: &str = "EditorAuthoring";
const TEXTURE: &str = "assets/textures/Quadrants.png";
const MESH: &str = "assets/ParticleAuthoringMesh.glb";

pub(in crate::headless_particles_3d) fn verify_cooked_authoring(output: &Path, package: &Path) -> Result {
    let result = (|| -> Result<Value> {
        let report: Value = serde_json::from_slice(&fs::read(output.join("p3d-04.json"))?)?;
        require(report["groups"]["authoring"]["passed"] == true, "run the successful authoring check before verifying its Cook archive")?;
        let source = output.join(format!("project/assets/scenes/{SCENE}.mscene.ron"));
        let archive = package.join(format!("assets/scenes/{SCENE}.mscene.bin"));
        let saved = me_scene::load_scene_ron(&source)?;
        let cooked = me_scene::load_scene_bin(&archive)?;
        require(saved == cooked, "production Cook changed the authored scene archive")?;
        let settings = cooked.entities.iter().find(|record| record.name == ENTITY).and_then(|record| record.particle_system_3d.as_ref()).ok_or("archive omitted authoring settings")?;
        let sprites = SpriteAssetIndex::scan(package)?;
        let sprite = sprites.resolve(settings.sprite_guid, &settings.sprite_path)?;
        let region = sprite.meta.sprite.region(sprite.dimensions()?, settings.sprite_slice_id)?;
        let authored_sprite = output.join("project").join(&settings.sprite_path);
        require(fs::read(&sprite.path)? == fs::read(&authored_sprite)?, "packaged Sprite differs from the authored source")?;
        let modules = cooked.entities.iter().find(|record| record.name == ENTITY).and_then(|record| record.particle_modules_3d.as_ref()).ok_or("archive omitted authoring modules")?;
        require(modules.mesh_guid.is_some() && modules.mesh_path == MESH && modules.render_mesh, "archive omitted the authored particle mesh binding or Render Mesh")?;
        let models = ModelAssetIndex::scan(package)?;
        let model = models.resolve(modules.mesh_guid, &modules.mesh_path)?;
        let authored_model = output.join("project").join(&modules.mesh_path);
        let model_bytes = fs::read(&model.path)?;
        require(model.guid == modules.mesh_guid && model_bytes == fs::read(authored_model)?, "packaged particle model or GUID differs from the authored source")?;
        Ok(json!({"archive": archive, "archive_blake3": blake3::hash(&fs::read(&archive)?).to_hex().to_string(), "settings": settings, "sprite_region": region.rect_px,
            "mesh_guid": model.guid, "mesh_path": model.relative, "mesh_blake3": blake3::hash(&model_bytes).to_hex().to_string()}))
    })();
    super::super::write_json(&output.join("p3d-04-cook.json"), &json!({"passed": result.is_ok(), "exit_code": u8::from(result.is_err()),
        "error": result.as_ref().err().map(ToString::to_string), "observations": result.as_ref().ok()}))?;
    println!("P3D-04 Editor Cook {}", if result.is_ok() { "passed" } else { "failed" });
    result.map(|_| ())
}

pub(in crate::headless_particles_3d) fn authoring(editor: &mut Editor, rows: &mut Vec<Value>) -> Result {
    let mut d = Driver::new(editor);
    d.dock(680.0, 1050.0, true);
    let source = d.editor.open("FixedStep")?;
    let author = source.with_file_name(format!("{SCENE}.mscene.ron"));
    fs::copy(source, &author)?;
    d.editor.open(SCENE)?;
    d.editor.select(ENTITY)?;
    let baseline = d.editor.history();
    d.click("OpenAddCompBtn")?;
    let menu = d.tree();
    if rect(&menu, "InspAddParticle3D").is_err() { d.click("MenuSub_comp-effects")?; }
    d.click("InspAddParticle3D")?;
    require(d.config()? == Some(ParticleSystem3D::default()), "Add Component did not create defaults")?;
    d.one_edit("add component", baseline, rows)?;
    d.undo();
    require(d.config()?.is_none(), "Undo Add Component did not remove the component")?;
    d.redo();
    require(d.config()? == Some(ParticleSystem3D::default()), "Redo Add Component did not restore defaults")?;

    let mut expected = ParticleSystem3D::default();
    for (id, option, update) in [
        ("Particle3DShape", 2, (|p: &mut ParticleSystem3D| p.shape = ParticleShape3D::Box { half_extents: [0.5; 3] }) as fn(&mut ParticleSystem3D)),
        ("Particle3DSpace", 1, |p| p.simulation_space = ParticleSimulationSpace::Local),
    ] {
        let before = d.editor.history();
        d.click_inspector(id)?;
        d.click(&format!("CanvasPick_{id}_{option}"))?;
        update(&mut expected);
        require(d.config()? == Some(expected.clone()), format!("{id} did not apply"))?;
        d.one_edit(id, before, rows)?;
    }
    for (id, update) in [
        ("Particle3DEnabled", (|p: &mut ParticleSystem3D| p.enabled = false) as fn(&mut ParticleSystem3D)),
        ("Particle3DAwake", |p| p.play_on_awake = false), ("Particle3DLoop", |p| p.looping = false),
    ] {
        let before = d.editor.history();
        d.click_inspector(id)?;
        update(&mut expected);
        require(d.config()? == Some(expected.clone()), format!("{id} did not apply"))?;
        d.one_edit(id, before, rows)?;
    }
    for (fields, update) in [
        (&[("duration", "2")][..], (|p: &mut ParticleSystem3D| p.duration = 2.0) as fn(&mut ParticleSystem3D)),
        (&[("seed", "37")], |p| p.seed = 37),
        (&[("shape.half_extents[0]", "1"), ("shape.half_extents[1]", "2"), ("shape.half_extents[2]", "3")], |p| p.shape = ParticleShape3D::Box { half_extents: [1.0, 2.0, 3.0] }),
        (&[("direction[0]", "1"), ("direction[1]", "0"), ("direction[2]", "2")], |p| p.direction = [1.0, 0.0, 2.0]),
        (&[("spread_degrees", "35")], |p| p.spread_degrees = 35.0),
        (&[("gravity[0]", "2"), ("gravity[1]", "-9.8"), ("gravity[2]", "1")], |p| p.gravity = [2.0, -9.8, 1.0]),
        (&[("start_speed[0]", "2"), ("start_speed[1]", "4")], |p| p.start_speed = [2.0, 4.0]),
        (&[("lifetime[0]", "0.25"), ("lifetime[1]", "0.75")], |p| p.lifetime = [0.25, 0.75]),
        (&[("start_size[0]", "0.5"), ("start_size[1]", "0.75")], |p| p.start_size = [0.5, 0.75]),
        (&[("rate_per_second", "30")], |p| p.rate_per_second = 30.0),
    ] {
        let before = d.editor.history();
        d.edit(fields, KeyCode::Enter)?;
        update(&mut expected);
        require(d.config()? == Some(expected.clone()), format!("{fields:?} did not commit the expected values"))?;
        d.one_edit(fields[0].0, before, rows)?;
    }
    for (fields, key) in [
        (&[("direction[0]", "0"), ("direction[2]", "0")][..], KeyCode::Enter),
        (&[("shape.half_extents[1]", "-1")], KeyCode::Enter), (&[("spread_degrees", "181")], KeyCode::Enter),
        (&[("gravity[0]", "7"), ("gravity[1]", "-1001")], KeyCode::Enter),
        (&[("lifetime[0]", "1")], KeyCode::Enter), (&[("seed", "91")], KeyCode::Escape),
    ] {
        let before = d.editor.history();
        d.edit(fields, key)?;
        require(d.config()? == Some(expected.clone()) && d.editor.history() == before, format!("invalid or cancelled {fields:?} changed author state"))?;
        d.press(KeyCode::Escape);
        rows.push(json!({"rejected_or_cancelled": fields, "history": before}));
    }
    let before = d.editor.history();
    let id = "Particle3DField_rate_per_second";
    d.reveal(id)?;
    let tree = d.tree();
    let (_, at) = hit(&tree, id)?;
    d.move_to(&tree, at);
    d.button(&tree, ElementState::Pressed);
    for dx in [12.0, 24.0, 36.0] { d.move_to(&tree, [at[0] + dx, at[1]]); }
    d.button(&tree, ElementState::Released);
    d.one_edit("continuous numeric drag", before, rows)?;
    let dragged = d.config()?.ok_or("missing dragged settings")?;
    require(dragged.rate_per_second > expected.rate_per_second, "continuous drag did not change Rate")?;
    d.undo();
    require(d.config()? == Some(expected.clone()), "one Undo did not restore the entire drag")?;
    d.redo();
    expected.rate_per_second = dragged.rate_per_second;
    require(d.config()? == Some(expected.clone()), "one Redo did not restore drag")?;

    for action in ["Particle3DAddBurst", "Particle3DAddBurst", "Particle3DDeleteBurst_1"] {
        let before = d.editor.history();
        d.click_inspector(action)?;
        if action == "Particle3DAddBurst" { expected.bursts.push(ParticleBurst { time_seconds: 0.0, count: 1 }); }
        else { expected.bursts.pop(); }
        require(d.config()? == Some(expected.clone()), format!("{action} did not update the burst table"))?;
        d.one_edit(action, before, rows)?;
    }
    let before = d.editor.history();
    d.edit(&[("bursts[0].time_seconds", "0.25"), ("bursts[0].count", "3")], KeyCode::Enter)?;
    expected.bursts[0] = ParticleBurst { time_seconds: 0.25, count: 3 };
    require(d.config()? == Some(expected.clone()), "burst row edit did not apply")?;
    d.one_edit("edit burst row", before, rows)?;

    d.open_group("Particle3DFoldOverLifetime", "Particle3DColorCurve")?;
    for (open, field, value) in [("Particle3DColorCurve", "key.rgba[0]", "0.5"), ("Particle3DSizeCurve", "key.multiplier", "2")] {
        let before = d.editor.history();
        d.click_inspector(open)?;
        d.edit(&[(field, value)], KeyCode::Enter)?;
        d.click("Particle3DCurveCancel")?;
        require(d.config()? == Some(expected.clone()) && d.editor.history() == before, format!("{open} Cancel authored data"))?;
        d.click_inspector(open)?;
        d.edit(&[(field, value)], KeyCode::Enter)?;
        d.click("Particle3DCurveApply")?;
        d.one_edit(open, before, rows)?;
        let previous = expected.clone();
        if open == "Particle3DColorCurve" { expected.color_gradient[0].value[0] = 0.5; }
        else { expected.size_curve[0].value = 2.0; }
        require(d.config()? == Some(expected.clone()), format!("{open} did not apply the selected key"))?;
        d.undo();
        require(d.config()? == Some(previous), format!("{open} Undo did not restore keys"))?;
        d.redo();
        require(d.config()? == Some(expected.clone()), format!("{open} Redo did not restore applied keys"))?;
    }
    d.open_group("Particle3DFoldRenderer", "Particle3DBlend")?;
    let before = d.editor.history();
    d.click_inspector("Particle3DBlend")?;
    d.click("CanvasPick_Particle3DBlend_1")?;
    expected.blend_mode = ParticleBlendMode::Additive;
    d.one_edit("blend", before, rows)?;
    let before = d.editor.history();
    d.edit(&[("max_particles", "17")], KeyCode::Enter)?;
    expected.max_particles = 17;
    d.one_edit("max alive", before, rows)?;
    let before = d.editor.history();
    d.click_inspector("Particle3DTexture")?;
    let abs = d.editor.state.project_root.join(TEXTURE);
    let asset = d.editor.state.asset_index.iter().position(|asset| asset.path == abs).ok_or("sprite missing from asset index")?;
    d.click(&format!("CanvasPick_Particle3DTexture_{asset}-1"))?;
    expected.sprite_guid = Some(AssetMeta::read(&abs, TEXTURE, ImporterKind::Sprite)?.guid);
    expected.sprite_path = TEXTURE.into();
    expected.sprite_slice_id = 1;
    require(d.config()? == Some(expected.clone()), "Renderer edits did not store blend, budget and Sprite region")?;
    d.one_edit("sprite region", before, rows)?;

    let modules = author_modules(&mut d, expected.sprite_guid, rows)?;
    let before = d.editor.history();
    d.click_inspector("Particle3DComponentMenu")?;
    d.click("Particle3DRemove")?;
    require(d.config()?.is_none() && d.modules()?.is_none(), "Remove Component did not clear the emitter and its modules")?;
    d.one_edit("remove component", before, rows)?;
    d.undo();
    require(d.config()? == Some(expected.clone()) && d.modules()? == Some(modules.clone()), "Undo Remove Component did not restore all fields")?;
    d.redo();
    require(d.config()?.is_none() && d.modules()?.is_none(), "Redo Remove Component did not clear the emitter and its modules")?;
    d.undo();
    d.key(KeyCode::KeyS, ModifiersState::CONTROL, None);
    require(!d.editor.state.scene_dirty, "production scene save left the document dirty")?;
    let saved = me_scene::load_scene_ron(&author)?;
    let record = saved.entities.iter().find(|entity| entity.name == ENTITY).ok_or("saved scene omitted the emitter entity")?;
    require(record.particle_system_3d.as_ref() == Some(&expected) && record.particle_modules_3d.as_ref() == Some(&modules), "saved scene lost Particle System 3D author fields")?;
    let binary = d.editor.output.join("EditorAuthoring.mscene.bin");
    me_scene::save_scene_bin(&binary, &saved)?;
    require(me_scene::load_scene_bin(&binary)? == saved, "binary scene roundtrip changed the authored scene")?;
    d.editor.open(SCENE)?;
    require(d.config()? == Some(expected.clone()) && d.modules()? == Some(modules.clone()), "production reopen lost fields")?;
    d.editor.select(ENTITY)?;
    d.click("PlayButton")?;
    require(d.editor.state.is_playing, "global Play did not start")?;
    let entity = d.editor.entity(ENTITY)?;
    d.editor.app.world.get_mut::<ParticleSystem3D>(entity).ok_or("Play author settings missing")?.seed = 40;
    d.click("StepButton")?;
    d.click("PlayButton")?;
    require(!d.editor.state.is_playing, "global Stop did not end Play")?;
    require(d.config()? == Some(expected) && d.modules()? == Some(modules.clone()), "global Stop failed to restore the pre-Play fields")?;
    // The copied legacy fixture only builds its startup scene until this saved scene is included.
    let project = me_project::Project::open(&d.editor.state.project_root)?;
    let startup = project.scene_list()?.catalog.startup()?.clone();
    let entry = project.scene_choices()?.into_iter().find(|entry| entry.path == format!("assets/scenes/{SCENE}.mscene.ron")).ok_or("missing authored scene sidecar")?;
    let mut manifest = project.manifest;
    let scenes = manifest.scenes.get_or_insert_with(|| vec![me_project::ProjectSceneEntry { guid: startup.guid, path: startup.path, enabled: true }]);
    if let Some(previous) = scenes.iter_mut().find(|scene| scene.path == entry.path) { *previous = entry; } else { scenes.push(entry); }
    me_project::atomic_ron(&project.root.join(me_project::PROJECT_FILE), &manifest, true)?;
    rows.push(json!({"author_roundtrip": "saved RON, binary archive, reopened and restored Play snapshot", "scene": format!("project/assets/scenes/{SCENE}.mscene.ron"), "binary": "EditorAuthoring.mscene.bin", "settings": d.config()?, "modules": modules}));
    Ok(())
}

fn author_modules(d: &mut Driver<'_>, guid: Option<me_base::AssetGuid>, rows: &mut Vec<Value>) -> Result<SerializedParticleModules3D> {
    use me_vfx::{FlipbookWrap2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D};

    let mesh_path = d.editor.state.project_root.join(MESH);
    let mesh_bytes = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/abyssal-garden/Models/boulder_cluster_a.glb"))?;
    fs::write(&mesh_path, &mesh_bytes)?;
    let meta = AssetMeta::for_path(MESH, ImporterKind::GltfMesh);
    meta.write(&mesh_path)?;
    d.editor.state.refresh_assets();
    let sprite = d.editor.state.project_root.join(TEXTURE);
    let asset = d.editor.state.asset_index.iter().position(|entry| entry.path == sprite).ok_or("sprite disappeared after mesh import")?;
    let mesh = d.editor.state.asset_index.iter().position(|asset| asset.path == mesh_path).ok_or("particle mesh missing from asset index")?;
    d.open_group("Particle3DFoldMesh", "Particle3DMesh")?;
    let before = d.editor.history();
    d.click_inspector("Particle3DMesh")?;
    d.click(&format!("CanvasPick_Particle3DMesh_{mesh}"))?;
    d.one_edit("Bind Mesh", before, rows)?;
    let mut expected = SerializedParticleModules3D { mesh_guid: Some(meta.guid), mesh_path: MESH.into(), ..Default::default() };
    require(d.modules()? == Some(expected.clone()), "Mesh picker did not store the selected model GUID and path")?;

    let before = d.editor.history();
    d.click_inspector("Particle3DRenderMesh")?;
    d.one_edit("Enable Render Mesh", before, rows)?;
    expected.render_mesh = true;
    require(d.modules()? == Some(expected.clone()), "Render Mesh did not store the authoring flag")?;
    d.sync(0);
    let entity = d.editor.entity(ENTITY)?;
    let world = &d.editor.app.world;
    if let Some(reason) = me_scene::particle_modules_3d::mesh_problem(world, entity) { return Err(format!("particle mesh resolution: {reason}").into()); }
    let runtime = world.get::<me_vfx::ParticleModules3D>(entity).ok_or("missing runtime particle modules")?;
    require(runtime.mesh.is_some(), "runtime emission mesh was not built")?;
    let render = runtime.render_mesh.as_ref().ok_or("runtime render mesh was not built")?;
    require(!render.vertices().is_empty() && !render.indices().is_empty(), "runtime render mesh has no indexed geometry")?;
    rows.push(json!({"mesh_guid": meta.guid, "mesh_path": MESH, "mesh_blake3": blake3::hash(&mesh_bytes).to_hex().to_string(),
        "emission_mesh": true, "render_vertices": render.vertices().len(), "render_indices": render.indices().len()}));

    d.open_group("Particle3DFoldStretch", "Particle3DField_stretch")?;
    let before = d.editor.history();
    d.edit(&[("stretch", "0.25")], KeyCode::Enter)?;
    d.one_edit("Stretch", before, rows)?;
    d.open_group("Particle3DFoldCollision", "Particle3DCollisionEnabled")?;
    let before = d.editor.history();
    d.click_inspector("Particle3DCollisionEnabled")?;
    d.one_edit("Enable Collision", before, rows)?;
    let before = d.editor.history();
    d.edit(&[("collision.restitution", "0.75"), ("collision.radius_scale", "0.5"), ("collision.layer_mask", "5")], KeyCode::Enter)?;
    d.one_edit("Collision parameters", before, rows)?;

    d.open_group("Particle3DFoldFlipbook", "Particle3DFlipbookEnabled")?;
    for (picker, option) in [
        ("Particle3DFlipbookAdd", format!("{asset}-1")), ("Particle3DFlipbookAdd", format!("{asset}-1")),
        ("Particle3DFlipbookAdd", asset.to_string()), ("Particle3DFlipbookFrame1", asset.to_string()),
        ("Particle3DFlipbookMode", "1".into()),
    ] {
        let before = d.editor.history();
        d.click_inspector(picker)?;
        d.click(&format!("CanvasPick_{picker}_{option}"))?;
        d.one_edit(picker, before, rows)?;
    }
    let before = d.editor.history();
    d.click_inspector("Particle3DFlipbookDelete2")?;
    d.one_edit("Remove Flipbook frame", before, rows)?;
    for toggle in ["Particle3DFlipbookEnabled", "Particle3DFlipbookWrap"] {
        let before = d.editor.history();
        d.click_inspector(toggle)?;
        d.one_edit(toggle, before, rows)?;
    }
    let before = d.editor.history();
    d.edit(&[("flipbook.mode.fps", "18"), ("flipbook.start_phase", "1")], KeyCode::Enter)?;
    d.one_edit("Flipbook playback", before, rows)?;

    expected.stretch = 0.25;
    expected.collision.enabled = true;
    expected.collision.restitution = 0.75;
    expected.collision.radius_scale = 0.5;
    expected.collision.layer_mask = 5;
    expected.flipbook.enabled = true;
    expected.flipbook.wrap = FlipbookWrap2D::Clamp;
    expected.flipbook.mode = ParticleFlipbookMode2D::FixedFps { fps: 18.0 };
    expected.flipbook.start_phase = me_vfx::FlipbookStartPhase2D::FixedFrame(1);
    expected.flipbook.frames = [1, 0].map(|sprite_slice_id| ParticleFlipbookFrame2D { sprite_guid: guid, sprite_path: TEXTURE.into(), sprite_slice_id }).to_vec();
    require(d.modules()? == Some(expected.clone()), "Inspector did not store the advanced particle modules")?;
    Ok(expected)
}

impl Driver<'_> {
    fn modules(&mut self) -> Result<Option<SerializedParticleModules3D>> {
        let entity = self.editor.entity(ENTITY)?;
        Ok(self.editor.app.world.get::<SerializedParticleModules3D>(entity).cloned())
    }

    fn config(&mut self) -> Result<Option<ParticleSystem3D>> {
        let entity = self.editor.entity(ENTITY)?;
        Ok(self.editor.app.world.get::<ParticleSystem3D>(entity).cloned())
    }

    fn one_edit(&self, action: &str, before: (usize, usize, bool), rows: &mut Vec<Value>) -> Result {
        let after = self.editor.history();
        rows.push(json!({"transaction": action, "before": before, "after": after}));
        require(after == (before.0 + 1, 0, true), format!("{action}: expected one transaction, {before:?} -> {after:?}"))
    }

    fn open_group(&mut self, header: &str, marker: &str) -> Result {
        if rect(&self.tree(), marker).is_err() { self.click_inspector(header)?; }
        Ok(())
    }

    pub(super) fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL, None); }
    fn redo(&mut self) { self.key(KeyCode::KeyY, ModifiersState::CONTROL, None); }

    pub(super) fn reveal(&mut self, id: &str) -> Result {
        let mut previous_distance = f32::INFINITY;
        loop {
            let tree = self.tree();
            let [x, y] = center(rect(&tree, id)?);
            let body = rect(&tree, "InspectorBody")?;
            // A center on the bottom edge can belong to the status bar.
            if body.contains(x, y) && super::hover_name(&tree, x, y) == id { return Ok(()); }
            let target = center(body);
            let delta = target[1] - y;
            require(delta.abs() < previous_distance, format!("Inspector wheel could not reveal {id} at ({x}, {y}) in {body:?}"))?;
            previous_distance = delta.abs();
            self.wheel(&tree, target, delta.signum());
        }
    }

    pub(super) fn click_inspector(&mut self, id: &str) -> Result {
        self.reveal(id)?;
        self.click(id)
    }

    pub(super) fn edit(&mut self, fields: &[(&str, &str)], finish: KeyCode) -> Result {
        for (field, value) in fields {
            let id = format!("Particle3DField_{field}");
            if field.starts_with("key.") { self.click(&id)?; } else { self.click_inspector(&id)?; }
            self.input.handle_ime_commit(value, &mut self.editor.state);
        }
        self.press(finish);
        Ok(())
    }
}
