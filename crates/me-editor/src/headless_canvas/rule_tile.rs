//! Fixed-candidate RuleTile verification through the Editor document, input and render paths.

mod ui;

use super::{Verification, VerifyResult, copy_fixture};
use crate::state::{EditorLayout, GameAspect};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::tilemap::{CellCoord, Tilemap};
use me_render::{CanvasDraw, tilemap::TilemapStats};
use me_scene::TransactionLog;
use me_ui::{UiRect, paint::{PaintOutput, ViewportSlotRect}};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::ElementState::{Pressed, Released}, keyboard::{KeyCode, ModifiersState}};

const PACK: &str = "assets/tilemap-rule-tile";
const MAIN: &str = "assets/tilemap-rule-tile/scenes/Main.mscene.ron";
const WALL: &str = "assets/tilemap-rule-tile/Tiles/Wall.ruletile.ron";
const GOLD: &str = "assets/tilemap-rule-tile/Tiles/StaticGold.tile.ron";
const SWATCH: &str = "assets/tilemap-rule-tile/Textures/RuleSwatches.png";
const CHUNKS: [[i32; 2]; 4] = [[-1, -1], [0, -1], [-1, 0], [0, 0]];
const SIZE: [u32; 2] = [320, 180];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];
const ORANGE: [u8; 4] = [255, 128, 0, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const GOLD_POINT: [u32; 2] = [252, 86];
const GOLD_COLOR: [u8; 4] = [255, 217, 0, 255];
const INITIAL: [([u32; 2], [u8; 4]); 9] = [
    ([156, 94], GREEN), ([164, 86], ORANGE), ([156, 78], CYAN), ([156, 74], YELLOW),
    ([172, 94], CYAN), ([175, 94], YELLOW), ([148, 78], BLUE), ([204, 86], RED), ([228, 86], [255; 4]),
];

pub(super) fn verify(output: &Path, args: &[String]) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    if let Some(index) = args.iter().position(|arg| arg == "--rule-tile-project") {
        let project = Path::new(args.get(index + 1).ok_or("missing --rule-tile-project path")?).canonicalize()?;
        let sampling = args.get(index + 2).ok_or("expected atlas or fallback after external project path")?;
        assert!(matches!(sampling.as_str(), "atlas" | "fallback"), "unexpected sampling mode {sampling}");
        let mut replay = Replay::new(&project, &output)?;
        let (image, stats) = replay.capture(2, sampling)?;
        assert_initial(&image);
        assert_sampling(stats, sampling);
        if sampling == "fallback" {
            replay.open_asset(WALL);
            assert!(replay.has("RuleTileAtlasFallback") && replay.has("RuleTileOpenAtlasBtn"), "missing source fallback controls");
        }
        println!("RuleTile Editor {sampling}: {} visible quads", stats.quads);
        return Ok(());
    }

    let fixture = std::env::current_dir()?.join(PACK);
    let project = copy_project(&fixture, &output.join("project"))?;
    let edit = copy_project(&fixture, &output.join("edit/project"))?;
    let broken = copy_project(&fixture, &output.join("missing-rule-slice/project"))?;
    let mut replay = Replay::new(&project, &output)?;
    let (initial, stats) = replay.capture(2, "source")?;
    assert_initial(&initial);
    assert_sampling(stats, "source");
    let adapter = replay.editor.gpu.adapter.get_info();
    let gold = initial.get_pixel(GOLD_POINT[0], GOLD_POINT[1]).0;
    println!("RuleTile Editor GPU {} / {:?}; source: 10 RGBA points; gold={gold:?}", adapter.name, adapter.backend);
    let gpu = replay.editor.gpu.clone();
    drop(replay);

    let sprite = broken.join(SWATCH);
    let mut meta = AssetMeta::read(&sprite, SWATCH, ImporterKind::Sprite)?;
    let before = meta.sprite.slices.len();
    meta.sprite.slices.retain(|slice| slice.id != 4);
    assert_eq!((before, meta.sprite.slices.len()), (6, 5));
    meta.write(&sprite)?;
    let mut replay = Replay::with_gpu(&broken, &output, [1600, 900], gpu.clone());
    replay.open()?;
    let (damaged, stats) = replay.capture(2, "missing-slice")?;
    assert_eq!(stats.sampling.missing, 1);
    for (x, y, pixel) in damaged.enumerate_pixels() {
        let expected = if (160..168).contains(&x) && (82..90).contains(&y) { MAGENTA } else { initial.get_pixel(x, y).0 };
        assert_eq!(pixel.0, expected, "missing-slice isolation at ({x},{y})");
    }
    replay.open_asset(WALL);
    assert!(replay.has("RuleMissingSlice_4") && replay.has("RuleRebindSlice_4") && replay.has("RuleLocateSprite_4"));
    println!("RT-10 Editor missing slice: exactly 64 changed pixels, RuleCard_4 diagnostic present");
    drop(replay);

    let mut replay = Replay::with_gpu(&edit, &output, [1600, 900], gpu.clone());
    replay.open()?;
    replay.verify_static_neighbor(&initial)?;
    replay.verify_brush(&initial)?;
    replay.verify_rule_authoring()?;
    replay.verify_play_save_reopen(&initial)?;
    replay.verify_creation()?;
    drop(replay);
    for dimensions in [[1600, 900], [1024, 720], [880, 640]] {
        let mut replay = Replay::with_gpu(&project, &output, dimensions, gpu.clone());
        replay.open()?;
        replay.verify_narrow()?;
    }
    println!("RT-01/11 Editor: hit geometry and 200 px Inspector/Tile Palette at three window sizes");
    Ok(())
}

fn copy_project(fixture: &Path, project: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    fs::create_dir_all(project.parent().unwrap())?;
    fs::create_dir(project)?;
    copy_fixture(fixture, &project.join(PACK))?;
    Ok(project.to_owned())
}

fn assert_initial(image: &image::RgbaImage) {
    for (point, color) in INITIAL { pixel(image, point, color); }
    pixel(image, GOLD_POINT, GOLD_COLOR);
    pixel(image, center(1, 1), BLACK);
}

fn assert_sampling(stats: TilemapStats, mode: &str) {
    let sampling = stats.sampling;
    assert_eq!((stats.visible_chunks, stats.quads, sampling.missing), (4, 20, 0), "{mode}");
    let expected = match mode { "source" => (20, 0, 0), "atlas" => (0, 20, 0), "fallback" => (0, 0, 20), _ => unreachable!() };
    assert_eq!((sampling.source, sampling.atlas, sampling.source_fallback), expected, "actual Editor sampling for {mode}");
}

fn pixel(image: &image::RgbaImage, [x, y]: [u32; 2], expected: [u8; 4]) {
    assert_eq!(image.get_pixel(x, y).0, expected, "pixel ({x},{y})");
}

fn equal_frame(actual: &image::RgbaImage, expected: &image::RgbaImage, reason: &str) {
    let differences = actual.pixels().zip(expected.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differences, 0, "{reason}: changed pixels");
}

fn center(x: i32, y: i32) -> [u32; 2] { [(164 + 8 * x) as u32, (86 - 8 * y) as u32] }

pub(super) struct Replay {
    pub(super) editor: Verification,
    pub(super) output: PathBuf,
}

impl Replay {
    fn new(project: &Path, output: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let editor = Verification::new(project)?;
        let mut replay = Self { editor, output: output.to_owned() };
        replay.open()?;
        Ok(replay)
    }

    pub(super) fn with_gpu(project: &Path, output: &Path, dimensions: [u32; 2], gpu: std::sync::Arc<me_gpu::GpuDevice>) -> Self {
        Self { editor: Verification::with_gpu(project, dimensions, gpu), output: output.to_owned() }
    }

    pub(super) fn root(&self) -> &Path { &self.editor.state.project_root }

    fn open(&mut self) -> VerifyResult { self.open_at(MAIN) }

    pub(super) fn open_at(&mut self, relative: &str) -> VerifyResult {
        let path = self.root().join(relative);
        let editor = &mut self.editor;
        editor.state.apply_layout(EditorLayout::TwoByThree);
        editor.state.open_scene_document(&path, &mut editor.app)?;
        editor.state.game_aspect = GameAspect::Ratio16x9;
        editor.state.cam_target = me_base::Vec3::ZERO;
        editor.state.cam_distance = 25.0;
        editor.state.show_grid = false;
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        assert!(editor.state.scene_is_2d);
        Ok(())
    }

    pub(super) fn capture(&mut self, view_id: u32, label: &str) -> Result<(image::RgbaImage, TilemapStats), Box<dyn std::error::Error>> {
        let [w, h] = SIZE;
        let mut paint = PaintOutput::default();
        let rect = UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
        // Keep both slots present so real Scene brush ownership survives Game captures.
        paint.viewports.extend([0, 2].map(|view_id| ViewportSlotRect { view_id, rect }));
        let editor = &mut self.editor;
        let (scene, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let (mut scene, actual_w, actual_h) = if view_id == 0 { scene } else { game }.ok_or("RuleTile verification viewport missing")?;
        assert_eq!([actual_w, actual_h], SIZE);
        if view_id == 0 {
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
        }
        let compositor = &mut editor.compositor;
        let canvas = CanvasDraw { primitives: compositor.canvas.primitives(view_id), glyph_atlas: Some(&compositor.glyph_atlas) };
        let (bytes, stats) = compositor.scene_renderer.render_headless_capture_with_draws(&scene, w, h, canvas)?;
        let image = image::RgbaImage::from_raw(w, h, bytes).ok_or("invalid RuleTile GPU readback")?;
        image.save(self.output.join(format!("{label}.png")))?;
        Ok((image, stats.frame_2d.tilemap))
    }

    pub(super) fn history(&self) -> (usize, usize) {
        let log = self.editor.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    pub(super) fn entity_layer(&mut self) -> me_ecs::Entity { self.editor.entity("WallLayer") }

    pub(super) fn layer(&mut self) -> &Tilemap {
        let layer = self.entity_layer();
        self.editor.app.world.get::<Tilemap>(layer).unwrap()
    }

    fn revisions(&mut self) -> [u64; 4] { CHUNKS.map(|coord| self.layer().chunk(coord).unwrap().revision()) }

    fn verify_brush(&mut self, initial: &image::RgbaImage) -> VerifyResult {
        self.choose_wall_brush("Paint")?;
        let revisions = self.revisions();
        let history = self.history();
        let dirty = self.editor.state.scene_dirty;
        let scene = self.capture(0, "scene-warm")?.0;
        assert_initial(&scene);
        assert_eq!(self.capture(0, "scene-steady")?.1.uploaded_chunks, 0);
        let fill = self.cell_point(1, 1);
        self.editor.move_cursor(fill);
        let (hover, stats) = self.capture(0, "preview-hover")?;
        pixel(&hover, center(0, 0), GREEN);
        let [x, y] = center(1, 1);
        let [r, g, b, a] = hover.get_pixel(x, y).0;
        assert!(r == 0 && g == 0 && (194..=197).contains(&b) && a == 255, "0.55 linear blue preview: [{r},{g},{b},{a}]");
        assert_eq!(stats.uploaded_chunks, 0);
        self.editor.pointer(fill, Pressed);
        assert!(self.editor.state.tile_brush.captured());
        let (drag, stats) = self.capture(0, "preview-stroke")?;
        pixel(&drag, center(0, 0), GREEN);
        assert_eq!(stats.uploaded_chunks, 0);
        self.key(KeyCode::Escape, ModifiersState::empty());
        self.editor.move_cursor([0.0, 0.0]);
        self.editor.pointer([0.0, 0.0], Released);
        let (cancelled, stats) = self.capture(0, "preview-cancelled")?;
        equal_frame(&cancelled, &scene, "Esc restores Scene");
        assert_eq!(stats.uploaded_chunks, 0);
        assert_eq!(self.revisions(), revisions);
        assert_eq!(self.history(), history);
        assert_eq!(self.editor.state.scene_dirty, dirty);
        println!("RT-07 Editor: hover/stroke/cancel, 0.55 preview, 0 uploaded chunks");

        self.editor.click_position(fill);
        let painted_revisions = self.revisions();
        assert_revision_delta(revisions, painted_revisions, [false, false, false, true]);
        let painted = self.capture(2, "painted")?.0;
        pixel(&painted, center(0, 0), GREEN);
        pixel(&painted, center(1, 1), BLUE);
        self.click("TilePaletteErase");
        let erase = self.cell_point(-1, 0);
        self.editor.click_position(erase);
        let erased_revisions = self.revisions();
        assert_revision_delta(painted_revisions, erased_revisions, [true; 4]);
        let erased = self.capture(2, "erased")?.0;
        pixel(&erased, center(-1, 0), BLACK);
        pixel(&erased, center(0, 0), CYAN);
        pixel(&erased, [160, 86], YELLOW);
        assert_eq!(self.history(), (history.0 + 2, 0));

        let mut previous = erased_revisions;
        for (key, label, expected, affected, counts) in [
            (KeyCode::KeyZ, "undo-erase", &painted, [true; 4], (history.0 + 1, 1)),
            (KeyCode::KeyZ, "undo-paint", initial, [false, false, false, true], (history.0, 2)),
            (KeyCode::KeyY, "redo-paint", &painted, [false, false, false, true], (history.0 + 1, 1)),
            (KeyCode::KeyY, "redo-erase", &erased, [true; 4], (history.0 + 2, 0)),
        ] {
            self.key(key, ModifiersState::CONTROL);
            assert_eq!(self.history(), counts, "{label}");
            let next = self.revisions();
            assert_revision_delta(previous, next, affected);
            previous = next;
            equal_frame(&self.capture(2, label)?.0, expected, label);
        }
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        assert_eq!(self.history(), (history.0, 2));
        assert!(self.layer().tile_at(CellCoord::new(1, 1)).is_none());
        println!("RT-08 Editor: paint, erase, four Undo/Redo captures and exact revision scopes");
        Ok(())
    }
}

fn assert_revision_delta(before: [u64; 4], after: [u64; 4], affected: [bool; 4]) {
    for ((coord, old), (new, affected)) in CHUNKS.into_iter().zip(before).zip(after.into_iter().zip(affected)) {
        if affected { assert!(new > old, "chunk {coord:?} must advance ({old} → {new})"); }
        else { assert_eq!(new, old, "unaffected chunk {coord:?}"); }
    }
}
