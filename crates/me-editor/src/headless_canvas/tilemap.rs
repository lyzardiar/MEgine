//! Offscreen replay of the approved Tile Palette and Scene Brush UE.

mod authoring;
mod brush;
pub(super) mod topologies;
mod widgets;

use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use me_asset::{AssetMeta, ImporterKind, TileAsset};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, tilemap::{CellCoord, Tilemap}};
use me_gpu::GpuDevice;
use std::sync::Arc;
use me_scene::TransactionLog;
use me_ui::UiRect;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

const PACK: &str = "assets/tilemap-grid";
const MAIN: &str = "assets/tilemap-grid/scenes/Main.mscene.ron";
const PIXEL: &str = "assets/tilemap-grid/scenes/Pixel.mscene.ron";
const RED: &str = "assets/tilemap-grid/Tiles/Red.tile.ron";
const BLUE: &str = "assets/tilemap-grid/Tiles/Blue.tile.ron";
const SWATCH: &str = "assets/tilemap-grid/Textures/Swatches.png";
const DIMS: [u32; 2] = [1600, 900];

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let fixture = std::env::current_dir()?.join(PACK);
    fs::create_dir(&project)?;
    copy_fixture(&fixture, &project.join(PACK))?;
    let output = output.join("ue");
    fs::create_dir(&output)?;
    let mut replay = Replay::new(&project, &output, DIMS, None)?;
    let gpu = replay.ui.gpu.adapter.get_info();
    println!("Tilemap Editor GPU {} / {:?} (headless UiTree input, 1600x900, scale=1.0)", gpu.name, gpu.backend);

    replay.case("TP-01", authoring::create_and_dock)?;
    replay.case("TP-02", authoring::create_tiles)?;
    replay.case("TP-03", brush::pick_layer)?;
    replay.case("TP-04", brush::coordinate_projection)?;
    replay.case("TP-05", brush::cross_chunk_paint)?;
    replay.case("TP-06", brush::erase_and_overwrite)?;
    // TP-07/08 use their own copies. The canonical project retains the TP-05/06 edits.
    replay.case("TP-07", |r| r.isolated(&fixture, "out-of-bounds", brush::out_of_bounds))?;
    replay.case("TP-08", |r| brush::cancel_cases(r, &fixture))?;
    replay.case("TP-09", authoring::faults)?;
    replay.case("TP-10", |r| r.isolated(&fixture, "broken-layer", authoring::empty_and_invalid))?;
    replay.case("TP-11", |r| authoring::narrow(r, &fixture))?;
    replay.case("TP-12", authoring::save_reopen_play)?;
    Ok(())
}

struct Replay {
    ui: Verification,
    output: PathBuf,
    trace: BufWriter<File>,
}

impl Replay {
    fn new(project: &Path, output: &Path, dimensions: [u32; 2], gpu: Option<&Arc<GpuDevice>>) -> Result<Self, Box<dyn std::error::Error>> {
        fs::create_dir_all(output)?;
        let mut ui = match gpu {
            Some(gpu) => Verification::with_gpu(project, dimensions, Arc::clone(gpu)),
            None => Verification::with_dimensions(project, dimensions)?,
        };
        ui.state.apply_layout(EditorLayout::TwoByThree);
        let mut trace = BufWriter::new(File::create(output.join("input.tsv"))?);
        writeln!(trace, "headless\t{}x{}\tdpi=1.0", dimensions[0], dimensions[1])?;
        Ok(Self { ui, output: output.to_owned(), trace })
    }

    fn case(&mut self, id: &str, run: impl FnOnce(&mut Self) -> VerifyResult) -> VerifyResult {
        writeln!(self.trace, "{id}")?;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(self)));
        let counts = format!("undo={} redo={}", self.history().0, self.history().1);
        writeln!(self.trace, "{counts}")?;
        self.trace.flush()?;
        match result {
            Ok(Ok(())) => { println!("{id} PASS {counts}"); Ok(()) }
            Ok(Err(error)) => Err(format!("{id} FAIL {error}").into()),
            Err(payload) => {
                let detail = payload.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked");
                Err(format!("{id} FAIL {}", detail.lines().next().unwrap_or_default()).into())
            }
        }
    }

    fn isolated(&self, fixture: &Path, name: &str, run: impl FnOnce(&mut Self) -> VerifyResult) -> VerifyResult {
        let root = self.output.join(name);
        let project = root.join("project");
        copy_fixture(fixture, &project.join(PACK))?;
        let mut isolated = Self::new(&project, &root, DIMS, Some(&self.ui.gpu))?;
        run(&mut isolated)
    }

    fn root(&self) -> &Path { &self.ui.state.project_root }

    fn history(&self) -> (usize, usize) {
        let log = self.ui.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn layer(&self, layer: Entity) -> &Tilemap {
        self.ui.app.world.get::<Tilemap>(layer).expect("selected Tilemap")
    }

    fn dimensions(&self, layer: Entity) -> (usize, usize) {
        let layer = self.layer(layer);
        (layer.occupied_count(), layer.chunks().len())
    }

    fn guid(&self, tile: &str) -> AssetGuid {
        AssetMeta::read(&self.root().join(tile), tile, ImporterKind::Tile).expect("fixture Tile sidecar").guid
    }

    fn tile_guid(&self, layer: Entity, x: i32, y: i32) -> Option<AssetGuid> {
        self.layer(layer).tile_at(CellCoord { x, y }).map(|tile| tile.tile_guid)
    }

    fn rect(&mut self, name: &str) -> UiRect {
        find_named_rect(&self.ui.tree(), name).unwrap_or_else(|| panic!("missing control {name}"))
    }

    fn has(&mut self, name: &str) -> bool { find_named_rect(&self.ui.tree(), name).is_some() }

    fn click(&mut self, name: &str) {
        let rect = self.rect(name);
        let point = center(rect);
        let tree = self.ui.tree();
        let hit = hover_name(&tree, point[0], point[1]);
        let hit_node = tree.hit_test(point[0], point[1]).and_then(|id| tree.get(id)).map(|node| (&node.name, node.computed_rect));
        assert_eq!(hit, name, "control {name} at {rect:?} is covered or outside its clip: hit {hit_node:?}");
        writeln!(self.trace, "control\t{name}\t{:.1}\t{:.1}\t{:.1}\t{:.1}", rect.x, rect.y, rect.width, rect.height).unwrap();
        self.ui.click_position(point);
    }

    fn click_cell(&mut self, x: i32, y: i32) {
        let point = self.cell_point(x, y);
        self.pointer(point, ElementState::Pressed);
        self.pointer(point, ElementState::Released);
    }

    fn move_to(&mut self, point: [f32; 2]) {
        let hit = hover_name(&self.ui.tree(), point[0], point[1]);
        writeln!(self.trace, "move\t{:.2}\t{:.2}\t{hit}", point[0], point[1]).unwrap();
        self.ui.move_cursor(point);
    }

    fn pointer(&mut self, point: [f32; 2], action: ElementState) {
        let hit = hover_name(&self.ui.tree(), point[0], point[1]);
        writeln!(self.trace, "left-{action:?}\t{:.2}\t{:.2}\t{hit}", point[0], point[1]).unwrap();
        self.ui.pointer(point, action);
        let brush = &self.ui.state.tile_brush;
        writeln!(self.trace, "brush\t{:?}\t{:?}\t{}\t{:?}", brush.mode(), brush.target(), crate::controls::tile_brush::blocked(&self.ui.state), brush.status(&self.ui.app, &self.ui.state)).unwrap();
    }

    fn key(&mut self, key: KeyCode, modifiers: ModifiersState) {
        let _ = self.ui.tree();
        writeln!(self.trace, "key\t{key:?}\t{modifiers:?}").unwrap();
        self.ui.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.ui.controls.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: None },
                &mut self.ui.state, &mut self.ui.app, Some(&mut self.ui.compositor.scene_renderer));
        }
        self.ui.controls.modifiers = ModifiersState::empty();
        self.ui.app.tick_edit_only();
    }

    fn text(&mut self, value: &str) {
        self.ui.controls.handle_ime_commit(value, &mut self.ui.state);
        writeln!(self.trace, "text\t{value:?}").unwrap();
    }

    fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL); }
    fn redo(&mut self) { self.key(KeyCode::KeyY, ModifiersState::CONTROL); }

    fn capture(&mut self, name: &str) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
        self.ui.capture(&self.output.join(format!("{name}.png")))
    }

    fn scene_slot(&mut self) -> UiRect { self.rect("scene_view") }

    fn project(&mut self, world: Vec3) -> [f32; 2] {
        let slot = self.scene_slot();
        let [rw, rh] = crate::viewport_dimensions(&self.ui.app.world, [slot.width, slot.height]);
        let camera = self.ui.state.build_scene_camera(rw as f32 / rh as f32);
        let clip = camera.proj * camera.view * world.extend(1.0);
        [slot.x + (1.0 + clip.x / clip.w) * slot.width * 0.5,
         slot.y + (1.0 - clip.y / clip.w) * slot.height * 0.5]
    }

    fn cell_point(&mut self, x: i32, y: i32) -> [f32; 2] {
        let point = self.project(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0));
        assert_eq!(hover_name(&self.ui.tree(), point[0], point[1]), "scene_view", "projected cell ({x},{y}) is outside Scene content");
        point
    }

    fn frame_cells(&mut self) {
        let slot = self.scene_slot();
        self.ui.state.cam_target = Vec3::ZERO;
        let half_height = (18.0 * slot.height / slot.width).max(3.0);
        self.ui.state.cam_distance = half_height / 0.45;
    }

    fn open_fixture(&mut self) {
        let path = self.root().join(MAIN);
        self.ui.state.open_scene_document(&path, &mut self.ui.app).expect("open Tilemap scene through the editor document workflow");
        assert_eq!(self.ui.state.active_scene_path.as_deref(), Some(path.as_path()));
        assert!(self.ui.state.scene_is_2d);
        self.frame_cells();
    }

    fn select_entity(&mut self, name: &str) -> Entity {
        let entity = self.ui.entity(name);
        self.click(&format!("EntityRow_{}", entity.to_bits()));
        assert_eq!(self.ui.state.selected, Some(entity));
        entity
    }

    fn keyboard_text(&mut self, code: KeyCode, value: &str) {
        writeln!(self.trace, "key-text\t{code:?}\t{value:?}").unwrap();
        self.ui.controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: Some(value) },
            &mut self.ui.state, &mut self.ui.app, None);
        self.ui.controls.route_key(EditorKeyInput { code: Some(code), pressed: false, repeat: false, text: None },
            &mut self.ui.state, &mut self.ui.app, None);
    }

    fn mouse_button(&mut self, point: [f32; 2], button: MouseButton, action: ElementState) {
        self.move_to(point);
        let tree = self.ui.tree();
        self.ui.controls.handle_mouse_button(button, action, &tree, &mut self.ui.state, &mut self.ui.app, Some(&mut self.ui.compositor.scene_renderer));
    }

    fn asset(&self, path: &str) -> TileAsset {
        TileAsset::load(&self.root().join(path)).expect("Tile asset schema")
    }
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
