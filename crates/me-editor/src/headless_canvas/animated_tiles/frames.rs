//! Fixed-step pixel, chunk upload, persistence and derived-geometry assertions.

use super::*;
use me_base::Vec3;
use me_ecs::{DetectChanges, Entity, WorldTransform};
use me_ecs::tilemap::Tilemap;
use me_physics::{ComputedTileColliderChunks2D, PhysicsEvents2D};
use me_scene::{TransactionLog, tilemap_physics::solid_cell_outlines};

const COLORS: [[u8; 4]; 6] = [[0, 0, 0, 255], [255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 0, 255], [0, 255, 255, 255]];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];
const LAYERS: [&str; 2] = ["AnimLayer", "ConveyorLayer"];
const POINTS: [[i32; 2]; 15] = [
    [-17, -1], [-16, -1], [-1, -1], [0, -1], [15, -1], [16, -1],
    [-18, 4], [-17, 4], [-4, 2], [0, 2], [18, 2],
    [-2, -6], [-1, -6], [0, -6], [1, -6],
];
const PROBES: [(usize, [i32; 2]); 10] = [
    (0, [-17, -1]), (0, [-16, -1]), (0, [0, -1]), (0, [16, -1]),
    (0, [-18, 4]), (0, [-4, 2]), (0, [0, 2]), (0, [18, 2]),
    (1, [-2, -6]), (1, [0, -6]),
];

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct Sample {
    cell: [i32; 2],
    phase: Option<i32>,
    frame: Option<u8>,
    rgba: [u8; 4],
}

#[derive(Serialize)]
struct Frame {
    step: u32,
    points: Vec<Sample>,
    uploaded: [Vec<[i32; 2]>; 2],
    visible: usize,
    culled: usize,
    crate_y: f32,
    contact_enters: usize,
}

fn phase_hash(x: i32, y: i32) -> i32 {
    let seed = 0x2026_A11E_u64.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let key = ((x as u32 as u64) << 32) | y as u32 as u64;
    let z = (key ^ seed).wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) % 40) as i32
}

fn truth(step: i32, i: usize, [x, y]: [i32; 2]) -> (Option<i32>, Option<u8>) {
    let (phase, frame) = match i {
        0..=5 => { let phase = (5 * x + 10 * y).rem_euclid(40); (phase, (step + phase) % 40 / 10) },
        6..=7 => { let phase = phase_hash(x, y); (phase, (step + phase) % 40 / 10) },
        8 => (0, step.min(29) / 10),
        9 => { let tick = step % 60; let tick = tick.min(59 - tick); (0, if tick < 10 { 0 } else if tick < 25 { 1 } else { 2 }) },
        10 => return (None, None),
        _ => (0, step % 20 / 10),
    };
    (Some(phase), Some(frame as u8))
}

fn center([x, y]: [i32; 2]) -> [u32; 2] { [(164 + x * 8) as u32, (86 - y * 8) as u32] }

fn chunk([x, y]: [i32; 2]) -> [i32; 2] { [x.div_euclid(16), y.div_euclid(16)] }

fn layer(index: usize) -> usize { usize::from(index >= 11) }

fn frame_points(image: &image::RgbaImage, step: u32, route: &str) -> Vec<Sample> {
    assert_eq!(image.get_pixel(8, 8).0, COLORS[0], "{route} background F{step:02}");
    POINTS.iter().enumerate().map(|(i, &cell)| {
        let (phase, frame) = truth(step as i32, i, cell);
        let id = frame.map_or(5, |n| n as usize + 1);
        let expected = match route {
            "static" if i != 10 => COLORS[1],
            "missing-frame" if id == 3 => COLORS[1],
            "missing-base" if i != 10 => MAGENTA,
            "rebound" if i < 6 && id == 3 => COLORS[2],
            "rebound" if id == 3 => COLORS[1],
            _ => COLORS[id],
        };
        let [x, y] = center(cell);
        let rgba = image.get_pixel(x, y).0;
        assert!(rgba.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= u8::from(matches!(route, "atlas" | "rebake" | "fallback"))),
            "{route} F{step:02} {cell:?}, pixel {rgba:?} expected {expected:?}");
        Sample { cell, phase, frame, rgba }
    }).collect()
}

fn changed_chunks(step: u32) -> [Vec<[i32; 2]>; 2] {
    let mut sets = [Vec::new(), Vec::new()];
    for (i, &cell) in POINTS.iter().enumerate() {
        if step == 0 || truth(step as i32, i, cell) != truth(step as i32 - 1, i, cell) {
            sets[layer(i)].push(chunk(cell));
        }
    }
    for set in &mut sets { set.sort_unstable(); set.dedup(); }
    sets
}

impl Replay {
    fn probe(&mut self, scene: &ExtractedScene, layer: Entity, [x, y]: [i32; 2]) -> Result<(image::RgbaImage, TilemapStats), Box<dyn std::error::Error>> {
        let mut scene = scene.clone();
        for entry in &mut scene.tilemaps.layers { entry.visible &= entry.entity == layer; }
        // A sub-cell frustum isolates one chunk without replacing its source or cache key.
        scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 10.0), -Vec3::Z, Vec3::Y, 0.25, 1.0);
        scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
        scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
        self.capture(&scene, 2, [8, 8])
    }

    pub(super) fn hot_frames(&mut self, output: &Path) -> VerifyResult {
        assert_eq!([phase_hash(-18, 4), phase_hash(-17, 4)], [34, 0]);
        assert_eq!([5, 10, 30].map(|step| changed_chunks(step)[0].len()), [3, 6, 4]);
        let directory = output.join("frames");
        fs::create_dir_all(&directory)?;
        self.start();
        self.editor.state.toggle_pause();
        let ids = LAYERS.map(|name| self.editor.entity(name));
        let body = self.editor.entity("CrateBox");
        let mut frames = Vec::with_capacity(61);
        let baseline = self.derived_geometry(ids);
        assert_eq!(baseline.1.chunks.len(), 2, "missing initial cross-seam collision");
        assert_eq!(baseline.2.len(), 2, "missing initial cross-seam shadow contours");
        let mut contact_seen = false;
        for step in 0..=60 {
            if step != 0 { self.step(); }
            assert_eq!(self.editor.state.play_step_count as u32, step);
            let scene = self.scene(2)?;
            let mut uploaded = [Vec::new(), Vec::new()];
            for (layer, cell) in PROBES {
                let (_, stats) = self.probe(&scene, ids[layer], cell)?;
                assert_eq!(stats.visible_chunks, 1, "isolated {cell:?} in {}", LAYERS[layer]);
                assert!(stats.uploaded_chunks <= 1, "one chunk per probe");
                if stats.uploaded_chunks == 1 { uploaded[layer].push(chunk(cell)); }
            }
            for chunks in &mut uploaded { chunks.sort_unstable(); }
            assert_eq!(uploaded, changed_chunks(step), "actual warm uploads at F{step:02}");
            let (image, stats) = self.capture(&scene, 2, SIZE)?;
            assert_eq!((stats.visible_chunks, stats.culled_chunks, stats.uploaded_chunks), (10, 1, 0), "full frame after isolated probes F{step:02}");
            let points = frame_points(&image, step, "source");
            image.save(directory.join(format!("F{step:02}.png")))?;
            assert_eq!(self.derived_geometry(ids), baseline, "tile revisions / collision / shadow changed at F{step:02}");
            let world = &self.editor.app.world;
            let crate_y = world.get::<WorldTransform>(body).ok_or("missing CrateBox transform")?.to_mat4().w_axis.y;
            assert!((crate_y + 4.6).abs() <= 0.005, "CrateBox displaced to {crate_y} at F{step:02}");
            let events = world.resource::<PhysicsEvents2D>();
            let contacts: Vec<_> = events.collisions.iter().filter(|event| [event.entity_a, event.entity_b].contains(&body)).collect();
            assert!(events.triggers.is_empty(), "unexpected trigger at F{step:02}");
            assert!(contacts.iter().all(|event| event.kind == me_physics::PhysicsEventKind::Enter), "CrateBox contact exited at F{step:02}");
            if !contacts.is_empty() {
                assert!(!contact_seen && step <= 2, "extra CrateBox contacts at F{step:02}");
                contact_seen = true;
            }
            frames.push(Frame { step, points, uploaded, visible: stats.visible_chunks, culled: stats.culled_chunks, crate_y, contact_enters: contacts.len() });
        }
        assert!(contact_seen, "CrateBox never contacted ConveyorLayer");
        let scene = self.scene(2)?;
        let (far, far_stats) = self.probe(&scene, ids[0], [320, 0])?;
        assert_eq!((far_stats.visible_chunks, far_stats.uploaded_chunks, far.get_pixel(4, 4).0), (1, 1, COLORS[3]), "culled block did not catch up at F60");
        write_json(output.join("editor-frames.json"), &frames)
    }

    fn derived_geometry(&self, ids: [Entity; 2]) -> (Vec<(Entity, [i32; 2], u64)>, ComputedTileColliderChunks2D, Vec<([i32; 2], u64, Vec<Vec<[f32; 2]>>)>, u32) {
        let world = &self.editor.app.world;
        let mut revisions: Vec<_> = ids.into_iter().flat_map(|entity| world.get::<Tilemap>(entity).unwrap().chunks().map(move |(key, data)| (entity, key, data.revision()))).collect();
        revisions.sort_unstable();
        let colliders = world.get::<ComputedTileColliderChunks2D>(ids[1]).unwrap().clone();
        let outlines = solid_cell_outlines(world, ids[1]).unwrap().chunks().iter().map(|(&key, data)| (key, data.revision, data.rings.clone())).collect();
        let shadow = world.entity(ids[1]).get_ref::<me_render::TilemapShadowOutlines2D>().unwrap().last_changed().get();
        (revisions, colliders, outlines, shadow)
    }

    pub(super) fn playback(&mut self, output: &Path) -> VerifyResult {
        let initial = self.game_frame()?.0;
        frame_points(&initial, 0, "static");
        for _ in 0..2 { assert_eq!(self.game_frame()?.1.uploaded_chunks, 0); }
        let _ = self.scene(0)?;
        self.click_control("SceneTileAnimToggle");
        assert!(!self.editor.state.scene_dirty);
        let scene = self.scene(0)?;
        let anim = self.editor.entity(LAYERS[0]);
        let (preview, _) = self.probe(&scene, anim, [-17, -1])?;
        assert_ne!(preview.get_pixel(4, 4).0, COLORS[1], "Scene preview still displays the base");
        self.click_control("SceneTileAnimToggle");
        self.start();
        self.editor.state.toggle_pause();
        let paused = self.game_frame()?.0;
        frame_points(&paused, 0, "source");
        for _ in 0..3 {
            self.editor.app.tick_edit_only();
            let (frame, stats) = self.game_frame()?;
            assert!(frame == paused);
            assert_eq!(stats.uploaded_chunks, 0);
            assert_eq!(self.editor.state.play_step_count, 0);
        }
        self.step();
        assert_eq!(self.editor.state.play_step_count, 1);
        frame_points(&self.game_frame()?.0, 1, "source");
        self.stop();
        assert!(!self.editor.state.scene_dirty);
        assert!(self.game_frame()?.0 == initial, "Stop did not restore the static edit frame");
        initial.save(output.join("editor-static.png"))?;
        Ok(())
    }

    pub(super) fn assert_brush_ghost(&mut self) -> VerifyResult {
        let mut scene = self.scene(0)?;
        scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
        scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
        let image = self.capture(&scene, 0, SIZE)?.0;
        for (x, expected) in [(-1.0, COLORS[3]), (0.0, COLORS[4])] {
            let clip = scene.camera.proj * scene.camera.view * Vec3::new(x + 0.5, -0.5, 0.0).extend(1.0);
            let px = ((1.0 + clip.x / clip.w) * SIZE[0] as f32 * 0.5) as u32;
            let py = ((1.0 - clip.y / clip.w) * SIZE[1] as f32 * 0.5) as u32;
            let pixel = image.get_pixel(px, py).0;
            assert!(pixel[..3].iter().zip(expected).all(|(&value, expected)| if expected == 0 { value <= 1 } else { (80..255).contains(&value) }),
                "animated ghost at ({x}, -1) expected translucent {expected:?}, got {pixel:?}");
        }
        Ok(())
    }

    pub(super) fn save_reopen(&mut self, output: &Path) -> VerifyResult {
        let path = self.root().join(MAIN);
        let sidecar = AssetMeta::sidecar_path(&path);
        let authored = me_scene::load_scene_ron(&path)?;
        let meta = fs::read(&sidecar)?;
        let e = &mut self.editor;
        e.state.save_current_scene(&mut e.app);
        let baseline = fs::read(&path)?;
        let history = self.history();
        self.start();
        for _ in 0..30 { self.step(); }
        frame_points(&self.game_frame()?.0, 30, "source");
        self.stop();
        assert_eq!(history, self.history());
        let e = &mut self.editor;
        assert!(!e.state.scene_dirty);
        e.state.save_current_scene(&mut e.app);
        assert!(fs::read(&path)? == baseline, "canonical Scene RON changed after Play/Stop");
        assert!(fs::read(&sidecar)? == meta, "Scene sidecar changed");
        e.state.open_scene_document(&path, &mut e.app)?;
        let reopened = me_scene::load_scene_ron(&path)?;
        let tilemaps = |scene: &me_scene::SceneAsset| scene.entities.iter().filter_map(|record| record.tilemap.clone()).collect::<Vec<_>>();
        assert_eq!(tilemaps(&reopened), tilemaps(&authored), "logical Tilemap payload changed");
        let archive = output.join("scene-roundtrip.mscene.bin");
        me_scene::save_scene_bin(&archive, &reopened)?;
        assert_eq!(tilemaps(&me_scene::load_scene_bin(&archive)?), tilemaps(&reopened));
        frame_points(&self.game_frame()?.0, 0, "static");
        Ok(())
    }

    pub(super) fn fault(&mut self, output: &Path, route: &str) -> VerifyResult {
        let steps: &[u32] = if route == "missing-base" { &[0] } else { &FAULT_STEPS };
        self.checkpoints(output, route, steps)
    }

    pub(super) fn atlas(&mut self, output: &Path, route: &str) -> VerifyResult {
        if route == "fallback" {
            let _ = self.scene(2)?;
            self.open_asset(WAVE);
            assert!(self.has("TileOpenAtlasBtn"), "source fallback recovery control");
        }
        self.checkpoints(output, route, &CHECKPOINTS)
    }

    fn checkpoints(&mut self, output: &Path, route: &str, steps: &[u32]) -> VerifyResult {
        let mut prior = 0;
        self.start();
        for &step in steps {
            for _ in prior..step { self.step(); }
            let (image, stats) = self.game_frame()?;
            frame_points(&image, step, route);
            match route {
                "atlas" | "rebake" => assert_eq!(stats.sampling.atlas, 15, "{route} F{step:02}"),
                "fallback" => assert_eq!(stats.sampling.source_fallback, 15, "{route} F{step:02}"),
                "missing-base" => assert_eq!(stats.sampling.missing, 14, "missing-base placeholder count"),
                _ => assert_eq!(stats.sampling.missing, 0, "{route} F{step:02}"),
            }
            image.save(output.join(format!("{route}-F{step:02}.png")))?;
            prior = step;
        }
        if route == "missing-frame" {
            let e = &mut self.editor;
            let mut warnings: Vec<_> = e.state.console_logs.iter().map(|entry| entry.message.clone()).collect();
            warnings.extend(e.compositor.scene_renderer.take_tilemap_warnings());
            warnings.retain(|message| message.contains("TileAnimationFrameFallback"));
            let count = warnings.len();
            warnings.sort_unstable();
            warnings.dedup();
            assert_eq!((count, warnings.len()), (4, 4), "expected one Editor warning per affected Tile/frame");
        }
        self.stop();
        Ok(())
    }

    pub(super) fn rebound_frame(&mut self, output: &Path) -> VerifyResult { self.checkpoints(output, "rebound", &[0]) }

    pub(super) fn warm_broken_frame(&mut self) -> VerifyResult {
        self.start();
        frame_points(&self.game_frame()?.0, 0, "missing-frame");
        self.stop();
        Ok(())
    }

    pub(super) fn history(&self) -> (usize, usize) {
        let log = self.editor.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }
}
