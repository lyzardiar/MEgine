//! Continuous Game captures and separate cache diagnostics.

use super::{MAIN, Replay, SIZE, VerifyResult, write_json};
use super::frames::{COLORS, LAYERS, POINTS, PROBES, center, changed_chunks, chunk, frame_points, layer, phase_hash};
use super::stability::{Stability, authored_fingerprints};
use me_app::Time;
use me_ecs::{Entity, LocalTransform};
use me_gpu::OffscreenCaptureTarget;
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, tilemap::{TilemapStats, tile_animation_clock}};
use me_scene::SceneName;
use serde::Serialize;
use serde_json::json;
use std::{fs, path::Path};

const LAST_STEP: u32 = 60;
const INSTANCE_BYTES: usize = 128;
const FAR: [i32; 2] = [20, 0];

#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct Upload {
    layer: String,
    coord: [i32; 2],
    bytes: usize,
}

#[derive(Serialize)]
struct Frame {
    step: u32,
    png: String,
    visible_chunks: usize,
    culled_chunks: usize,
    uploads: Vec<Upload>,
}

#[derive(Debug, Serialize)]
struct ChunkActivity {
    layer: String,
    coord: [i32; 2],
    visible: bool,
    phase_evaluations: usize,
    geometry_builds: usize,
    uploaded_bytes: usize,
}

type GameMeasurement = (image::RgbaImage, Frame, Vec<ChunkActivity>);

impl Replay {
    fn game_target(&self) -> OffscreenCaptureTarget {
        OffscreenCaptureTarget::new(&self.editor.gpu, SIZE[0], SIZE[1])
    }

    /// Render and read one Game frame, reusing the production compositor renderer and its cache.
    fn measured_game(&mut self, target: &OffscreenCaptureTarget, step: u32) -> Result<GameMeasurement, Box<dyn std::error::Error>> {
        let scene = self.scene(2)?;
        let editor = &mut self.editor;
        let compositor = &mut editor.compositor;
        let canvas = CanvasDraw { primitives: compositor.canvas.primitives(2), glyph_atlas: Some(&compositor.glyph_atlas) };
        let stats = compositor.scene_renderer.render_frame_with_draws(&scene,
            FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format }, canvas).tilemap;
        let activity: Vec<_> = compositor.scene_renderer.tilemap_chunk_stats().iter().map(|chunk| {
            let layer = editor.app.world.get::<SceneName>(chunk.layer).map_or("<unnamed>", |name| name.0.as_str()).to_owned();
            ChunkActivity { layer, coord: chunk.coord, visible: chunk.visible, phase_evaluations: chunk.phase_evaluations,
                geometry_builds: chunk.geometry_builds, uploaded_bytes: chunk.uploaded_bytes }
        }).collect();
        let mut uploads: Vec<_> = activity.iter().filter(|chunk| chunk.uploaded_bytes > 0)
            .map(|chunk| Upload { layer: chunk.layer.clone(), coord: chunk.coord, bytes: chunk.uploaded_bytes }).collect();
        uploads.sort_unstable();
        assert_eq!(uploads.len(), stats.uploaded_chunks, "F{step:02} upload rows must match renderer count");
        let rgba = target.readback_rgba8(&editor.gpu)?;
        let image = image::RgbaImage::from_raw(SIZE[0], SIZE[1], rgba).ok_or("invalid Game frame size")?;
        Ok((image, Frame { step, png: format!("F{step:02}.png"), visible_chunks: stats.visible_chunks, culled_chunks: stats.culled_chunks, uploads }, activity))
    }

    fn advance_to(&mut self, step: u32) {
        while self.editor.state.play_step_count < u64::from(step) { self.step(); }
        let world = &self.editor.app.world;
        let time = world.resource::<Time>();
        assert_eq!((self.editor.state.play_step_count, time.frame_count, time.fixed_steps_this_frame),
            (u64::from(step), u64::from(step), u32::from(step > 0)), "Game fixed step F{step:02}");
        assert_eq!(tile_animation_clock(world).completed_steps, u64::from(step), "Game tile clock F{step:02}");
    }

    pub(super) fn hot_frames(&mut self, output: &Path) -> VerifyResult {
        assert_eq!([phase_hash(-18, 4), phase_hash(-17, 4)], [34, 0]);
        assert_eq!([5, 10, 30].map(|step| changed_chunks(Some(step - 1), step)[0].len()), [3, 6, 4]);
        let directory = output.join("frames");
        fs::create_dir(&directory)?;
        let before = authored_fingerprints(self.root())?;
        let target = self.game_target();
        self.start();
        self.editor.state.toggle_pause();
        let mut stability = Stability::new(self);
        let mut frames = Vec::with_capacity(LAST_STEP as usize + 1);
        let mut activities = Vec::with_capacity(frames.capacity());
        for step in 0..=LAST_STEP {
            self.advance_to(step);
            let (image, mut frame, activity) = self.measured_game(&target, step)?;
            frame_points(&image, step, "source");
            let expected = expected_uploads(step.checked_sub(1), step);
            assert_eq!((frame.visible_chunks, frame.culled_chunks), (10, 1), "F{step:02} visible/culled");
            assert_eq!(frame.uploads, expected, "actual Game uploads F{step:02}");
            assert_main_activity(&activity, step);
            stability.observe(self, step)?;
            image.save(directory.join(&frame.png))?;
            frame.png = format!("frames/{}", frame.png);
            frames.push(frame);
            activities.push(json!({"step": step, "chunks": activity}));
        }
        self.stop();
        let after = authored_fingerprints(self.root())?;
        assert_eq!(before, after, "Game replay changed scene/tile source files or their sidecars");
        write_json(output.join("editor-stability.json"), &json!({"source": stability.finish(), "source_path": MAIN, "inputs_blake3": before}))?;
        write_json(output.join("editor-chunk-activity.json"), &activities)?;
        write_json(output.join("frames.json"), &json!({"frames": frames}))
    }

    pub(super) fn repeat_frames(&mut self, output: &Path) -> VerifyResult {
        let target = self.game_target();
        self.start();
        let mut samples = Vec::new();
        for step in [0, 5, 60] {
            self.advance_to(step);
            let (first, first_observation, _) = self.measured_game(&target, step)?;
            let (second, repeated, activity) = self.measured_game(&target, step)?;
            assert_eq!((repeated.visible_chunks, repeated.culled_chunks), (10, 1), "repeated Game visibility");
            assert!(repeated.uploads.is_empty(), "same-step Game render uploaded {:?}", repeated.uploads);
            assert!(activity.iter().all(|row| row.geometry_builds == 0), "same-step Game render rebuilt geometry");
            assert!(first == second, "same-step Game RGBA changed at F{step:02}");
            samples.push(json!({"step": step, "initial_uploads": first_observation.uploads, "repeat_uploads": repeated.uploads, "rgba_equal": true}));
        }
        self.stop();
        write_json(output.join("editor-repeat.json"), &samples)
    }

    pub(super) fn offscreen_entry(&mut self, output: &Path) -> VerifyResult {
        let target = self.game_target();
        self.start();
        let (_, cold, initial_activity) = self.measured_game(&target, 0)?;
        assert_eq!(cold.uploads, expected_uploads(None, 0));
        assert_eq!((cold.visible_chunks, cold.culled_chunks), (10, 1));
        assert_main_activity(&initial_activity, 0);
        self.advance_to(60);
        let (_, outside, outside_activity) = self.measured_game(&target, 60)?;
        assert_eq!((outside.visible_chunks, outside.culled_chunks), (10, 1));
        assert!(outside.uploads.iter().all(|upload| upload.coord != FAR));
        assert_main_activity(&outside_activity, 60);
        let world = &mut self.editor.app.world;
        let camera = world.resource::<ExtractedScene>().active_camera.ok_or("missing Game camera for offscreen entry")?;
        world.get_mut::<LocalTransform>(camera).ok_or("missing Game camera transform")?.translation[0] += 320.0;
        // Publish the moved runtime camera without advancing the animation past F60.
        self.editor.app.tick(0.0);
        let world = &self.editor.app.world;
        assert_eq!(world.resource::<Time>().fixed_steps_this_frame, 0);
        assert_eq!(tile_animation_clock(world).completed_steps, 60);
        assert_eq!(world.resource::<ExtractedScene>().camera.position.x, 320.0);
        let (image, inside, inside_activity) = self.measured_game(&target, 60)?;
        let [x, y] = center([0, 0]);
        assert_eq!(image.get_pixel(x, y).0, COLORS[3], "newly visible block did not sample the current F60 image");
        assert_eq!((inside.visible_chunks, inside.culled_chunks), (1, 10));
        assert_eq!(inside.uploads, [Upload { layer: LAYERS[0].into(), coord: FAR, bytes: INSTANCE_BYTES }]);
        let entry = far_activity(&inside_activity);
        assert!(entry.visible && entry.phase_evaluations > 0 && entry.geometry_builds > 0, "far block did not sample/build on viewport entry");
        let (same, repeated, _) = self.measured_game(&target, 60)?;
        assert!(same == image && repeated.uploads.is_empty(), "newly visible block did not stay in cache");
        image.save(output.join("editor-offscreen-entry.png"))?;
        self.stop();
        write_json(output.join("editor-offscreen.json"), &json!({"step": 60, "outside": far_activity(&outside_activity), "entry": entry,
            "same_step_uploads": repeated.uploads, "center_rgba": image.get_pixel(x, y).0}))
    }

    pub(super) fn chunk_diagnostics(&mut self, output: &Path) -> VerifyResult {
        self.start();
        let ids = LAYERS.map(|name| self.editor.entity(name));
        let mut previous = None;
        let mut probes = Vec::new();
        for step in [0, 4, 5, 9, 10, 29, 30, 59, 60] {
            self.advance_to(step);
            let scene = self.scene(2)?;
            let expected = expected_uploads(previous, step);
            for (layer, cell) in PROBES {
                let id: Entity = ids[layer];
                let (_, TilemapStats { visible_chunks, uploaded_chunks, .. }) = self.probe(&scene, id, cell)?;
                let coord = chunk(cell);
                let actual = self.editor.compositor.scene_renderer.tilemap_chunk_stats().iter()
                    .find(|row| row.visible && row.layer == id && row.coord == coord).ok_or("missing isolated chunk activity")?;
                let expected_bytes = expected.iter().find(|row| row.layer == LAYERS[layer] && row.coord == coord).map_or(0, |row| row.bytes);
                assert_eq!((visible_chunks, uploaded_chunks, actual.uploaded_bytes), (1, usize::from(expected_bytes > 0), expected_bytes),
                    "isolated {} {coord:?} F{step:02}", LAYERS[layer]);
                probes.push(json!({"step": step, "compared_from": previous, "layer": LAYERS[layer], "coord": coord,
                    "uploaded_chunks": uploaded_chunks, "uploaded_bytes": actual.uploaded_bytes, "phase_evaluations": actual.phase_evaluations,
                    "geometry_builds": actual.geometry_builds}));
            }
            previous = Some(step);
        }
        self.stop();
        write_json(output.join("editor-chunk-diagnostics.json"), &probes)
    }
}

fn far_activity(activity: &[ChunkActivity]) -> &ChunkActivity {
    activity.iter().find(|chunk| chunk.layer == LAYERS[0] && chunk.coord == FAR).expect("missing culled far-chunk telemetry")
}

fn assert_main_activity(activity: &[ChunkActivity], step: u32) {
    let far = far_activity(activity);
    assert_eq!((far.visible, far.phase_evaluations, far.geometry_builds, far.uploaded_bytes), (false, 0, 0, 0), "far-chunk work at F{step:02}");
    for (name, visible, culled) in [(LAYERS[0], 8, 1), (LAYERS[1], 2, 0)] {
        let rows: Vec<_> = activity.iter().filter(|chunk| chunk.layer == name).collect();
        let actual_visible = rows.iter().filter(|chunk| chunk.visible).count();
        assert_eq!((actual_visible, rows.len() - actual_visible), (visible, culled), "{name} F{step:02} visibility");
    }
    let unique: std::collections::BTreeSet<_> = activity.iter().map(|chunk| (chunk.layer.as_str(), chunk.coord)).collect();
    assert_eq!((activity.len(), unique.len()), (11, 11), "invalid Game chunk telemetry at F{step:02}");
}

fn expected_uploads(previous: Option<u32>, step: u32) -> Vec<Upload> {
    let mut uploads = Vec::new();
    for (layer_index, changed) in changed_chunks(previous, step).into_iter().enumerate() {
        for coord in changed {
            let count = POINTS.iter().enumerate().filter(|(index, cell)| layer(*index) == layer_index && chunk(**cell) == coord).count();
            uploads.push(Upload { layer: LAYERS[layer_index].into(), coord, bytes: count * INSTANCE_BYTES });
        }
    }
    uploads.sort_unstable();
    uploads
}
