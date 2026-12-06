use super::{Result, display};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, LightMode2D, LineRenderer2D, SortingGroup, SpriteRenderer};
use me_scene::{SceneAsset, format::{EntityRecord, SCENE_SCHEMA_VERSION, SerializedTilemap}};
use std::{fs, path::{Path, PathBuf}};

pub(super) const LINE: u64 = 3;
const SPRITE: u64 = 4;
const TILES: u64 = 6;
const ABC: [[f32; 2]; 3] = [[-4.0, 0.0], [0.0, 0.0], [0.0, 4.0]];
const HORIZONTAL: [[f32; 2]; 2] = [[-4.0, 0.0], [4.0, 0.0]];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const TILE_GUID: &str = "((162,162,92,122,123,105,80,71,188,116,238,161,117,201,118,168))";

type Probe = (u32, u32, [u8; 4], [u8; 4]);
const fn probe(x: u32, y: u32, rgba: [u8; 4]) -> Probe { (x, y, rgba, rgba) }
const fn half_red(x: u32, y: u32) -> Probe { (x, y, [187, 0, 0, 255], [189, 0, 0, 255]) }

#[derive(Clone, Copy)]
enum Cover { None, Sprite, Tiles }

pub(super) struct State {
    pub id: &'static str,
    pub label: &'static str,
    pub line: Option<LineRenderer2D>,
    pub probes: Vec<Probe>,
    pub triangles: u64,
    pub edges: Option<usize>,
    pub order: Vec<u64>,
    pub same_as: Option<&'static str>,
    pub line_z: f32,
    cover: Cover,
    cover_layer: &'static str,
    cover_order: i32,
    cover_first: bool,
    group_order: Option<i32>,
    parent_active: bool,
    transformed: bool,
}

impl State {
    fn new(id: &'static str, label: &'static str, points: &[[f32; 2]], triangles: u64, probes: Vec<Probe>) -> Self {
        Self { id, label, line: Some(LineRenderer2D { points: points.to_vec(), width: 0.5, color: [1.0, 0.0, 0.0, 1.0], ..Default::default() }),
            triangles, edges: None, probes, order: if triangles == 0 { vec![] } else { vec![LINE] }, same_as: None, line_z: 0.0, cover: Cover::None,
            cover_layer: "Default", cover_order: 0, cover_first: false, group_order: None, parent_active: true, transformed: false }
    }

    pub fn legacy() -> Self {
        Self { line: None, ..Self::new("LR-06", "legacy", &[], 0, vec![(128, 128, [0; 4], [255; 4])]) }
    }

    pub fn scene(&self) -> Result<SceneAsset> {
        let mut camera = entity(1, "Camera")?;
        camera.translation[2] = 10.0;
        camera.camera = Some(Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 8.0, clear_flags: CameraClearFlags::SolidColor,
            clear_color: [0.0, 0.0, 0.0, 1.0], near: 0.1, far: 100.0, ..Default::default() });
        let mut entities = vec![camera];
        let parent = self.group_order.is_some() || !self.parent_active || self.transformed;
        if parent {
            let mut root = entity(2, "Line parent")?;
            root.sibling_index = 2;
            root.active = self.parent_active;
            root.sorting_group = self.group_order.map(|order| SortingGroup { order_in_layer: order, ..Default::default() });
            if self.transformed {
                root.translation = [2.0, -3.0, 0.0];
                root.rotation = [0.0, 0.0, 0.6, 0.8];
                root.scale = [2.0, 3.0, 1.0];
            }
            entities.push(root);
        }
        if let Some(line) = &self.line {
            let mut row = entity(LINE, "Line")?;
            row.line_renderer_2d = Some(line.clone());
            row.parent_id = parent.then_some(2);
            row.sibling_index = if self.cover_first { 3 } else { 1 };
            row.translation[2] = self.line_z;
            if self.transformed {
                row.translation = [1.5, 2.0, self.line_z];
                row.rotation = [0.0, 0.0, -0.8, 0.6];
                row.scale = [0.5, 0.75, 1.0];
            }
            entities.push(row);
        }
        let sibling = if self.cover_first { 0 } else { 4 };
        match self.cover {
            Cover::None => (),
            Cover::Sprite => {
                let mut row = entity(SPRITE, "Blue Sprite")?;
                row.sibling_index = sibling;
                row.scale = [4.0, 4.0, 1.0];
                row.sprite = Some(SpriteRenderer { sprite_path: "assets/Textures/MaskSheet.png".into(), sprite_slice_id: 6,
                    color: [0.0, 0.0, 1.0, 1.0], light_mode: LightMode2D::Unlit, sorting_layer: self.cover_layer.into(), order_in_layer: self.cover_order, ..Default::default() });
                entities.push(row);
            }
            Cover::Tiles => {
                let mut grid = entity(5, "Grid")?;
                grid.sibling_index = sibling;
                grid.translation = [-0.5, -0.5, 0.0];
                grid.grid_2d = Some(Default::default());
                entities.push(grid);
                let mut row = entity(TILES, "Green Tilemap")?;
                row.parent_id = Some(5);
                row.tilemap = Some(ron::from_str::<SerializedTilemap>(&format!(r#"(light_mode:Unlit,
                    tiles:[(tile_guid:{TILE_GUID},tile_path:"assets/Tiles/Replay.tile.ron")],
                    chunks:[(coord:(0,0),cells:[(index:0,tile_index:0)])])"#)).map_err(display)?);
                entities.push(row);
            }
        }
        Ok(SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Line Renderer 2D".into(), physics_2d: Default::default(),
            physics_3d: Default::default(), audio_startup_snapshot: None, entities })
    }
}

fn entity(stable_id: u64, name: &str) -> Result<EntityRecord> {
    ron::from_str(&format!(r#"(stable_id:{stable_id},name:{name:?},tag:"",parent_id:None,
        translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#)).map_err(display)
}

pub(super) fn states() -> Vec<State> {
    let lr01 = |label, width, closed| {
        let mut state = State::new("LR-01", label, &ABC, if closed { 8 } else { 4 }, vec![
            probe(96, 96, if closed { RED } else { BLACK }), probe(112, 104, BLACK),
            probe(96, 122, if width == 1.0 { RED } else { BLACK }),
        ]);
        let line = state.line.as_mut().unwrap();
        state.edges = Some(if closed { 3 } else { 2 });
        line.closed = closed;
        line.width = width;
        if !closed { state.probes.extend([probe(64, 127, RED), probe(63, 127, BLACK)]); }
        state
    };
    let mut open_again = lr01("reopened-line", 0.5, false);
    open_again.same_as = Some("open");
    let mut states = vec![lr01("open", 0.5, false), lr01("closed", 0.5, true), open_again, lr01("wide", 1.0, false),
        State::new("LR-02", "miter", &ABC, 4, vec![probe(130, 130, RED), probe(133, 133, BLACK)]),
        State::new("LR-02", "bevel", &[ABC[0], ABC[1], [-4.0, 1.0]], 5, vec![probe(112, 127, RED), probe(137, 128, BLACK)])];
    for (label, closed, points, count, seam) in [
        ("closed-alpha", true, &[ABC[0], ABC[1], ABC[2], [-4.0, 4.0]][..], 8, half_red(61, 130)),
        ("open-alpha", false, &ABC[..], 4, half_red(130, 130)),
    ] {
        let mut state = State::new("LR-02", label, points, count, vec![seam]);
        let line = state.line.as_mut().unwrap();
        line.color[3] = 0.5;
        line.closed = closed;
        states.push(state);
    }
    let lr03 = |label, points: &[[f32; 2]], count, probes| State::new("LR-03", label, points, count, probes);
    let mut duplicate = lr03("duplicate-closed", &[ABC[0], ABC[0], [-3.999999, 0.0], ABC[1], ABC[2], ABC[0]], 8, vec![probe(96, 96, RED)]);
    duplicate.line.as_mut().unwrap().closed = true;
    duplicate.edges = Some(3);
    duplicate.same_as = Some("closed");
    states.push(duplicate);
    let mut two_closed = lr03("closed-two", &ABC[..2], 0, vec![probe(96, 127, BLACK)]);
    two_closed.line.as_mut().unwrap().closed = true;
    states.extend([
        lr03("empty", &[], 0, vec![probe(96, 127, BLACK)]),
        lr03("single", &ABC[..1], 0, vec![probe(64, 127, BLACK)]),
        two_closed,
        lr03("open-two", &ABC[..2], 2, vec![probe(96, 127, RED), probe(128, 127, BLACK)]),
        lr03("collinear", &[ABC[0], ABC[1], [4.0, 0.0]], 4, vec![probe(127, 127, RED), probe(128, 127, RED)]),
        lr03("reversal", &[ABC[0], ABC[1], ABC[0]], 4, vec![probe(127, 127, RED), probe(128, 127, BLACK)]),
    ]);
    for (label, edges) in [("open-two", 1), ("collinear", 2), ("reversal", 2), ("closed-two", 0)] {
        states.iter_mut().find(|state| state.label == label).unwrap().edges = Some(edges);
    }
    for label in ["zero-width", "zero-alpha", "disabled", "inactive-parent"] {
        let mut state = lr03(label, &ABC, 0, vec![probe(96, 127, BLACK)]);
        let line = state.line.as_mut().unwrap();
        match label {
            "zero-width" => line.width = 0.0,
            "zero-alpha" => line.color[3] = 0.0,
            "disabled" => line.enabled = false,
            _ => state.parent_active = false,
        }
        states.push(state);
    }
    for (label, line_order, line_layer, cover_layer, z, cover_first, group_order, cover) in [
        ("order-low", -1, "Default", "Default", 0.0, false, None, Cover::Sprite),
        ("order-high", 1, "Default", "Default", 0.0, false, None, Cover::Sprite),
        ("layer-low", 1, "Background", "Foreground", 0.0, false, None, Cover::Sprite),
        ("layer-high", -1, "Foreground", "Background", 0.0, false, None, Cover::Sprite),
        ("z-low", 0, "Default", "Default", -1.0, false, None, Cover::Tiles),
        ("z-high", 0, "Default", "Default", 1.0, false, None, Cover::Tiles),
        ("hierarchy-first", 0, "Default", "Default", 0.0, false, None, Cover::Tiles),
        ("hierarchy-last", 0, "Default", "Default", 0.0, true, None, Cover::Tiles),
        ("in-group", 10, "Default", "Default", 0.0, false, Some(-1), Cover::Sprite),
        ("out-of-group", 10, "Default", "Default", 0.0, false, None, Cover::Sprite),
    ] {
        let line_on_top = matches!(label, "order-high" | "layer-high" | "z-high" | "hierarchy-last" | "out-of-group");
        let (object, color) = if matches!(cover, Cover::Sprite) { (SPRITE, BLUE) } else { (TILES, GREEN) };
        let mut state = State::new("LR-04", label, &HORIZONTAL, 2, vec![probe(128, 128, if line_on_top { RED } else { color })]);
        let line = state.line.as_mut().unwrap();
        line.sorting_layer = line_layer.into();
        line.order_in_layer = line_order;
        state.cover = cover;
        state.cover_layer = cover_layer;
        state.cover_first = cover_first;
        state.line_z = z;
        state.group_order = group_order;
        state.order = if line_on_top { vec![object, LINE] } else { vec![LINE, object] };
        states.push(state);
    }
    states
}

pub(super) fn archived(label: &'static str, transformed: bool, same_as: Option<&'static str>) -> State {
    let mut state = State::new("LR-06", label, &[ABC[0], [-2.0, -2.0], ABC[2]], 7,
        vec![(96, 96, [70, 98, 151, 255], [72, 100, 153, 255]), probe(160, 160, BLACK)]);
    // A point on the closing segment; RGB is the sRGB encoding of the linear RGBA blended over black.
    let line = state.line.as_mut().unwrap();
    line.closed = true;
    line.width = 0.75;
    line.color = [0.125, 0.25, 0.625, 0.5];
    line.sorting_layer = "Foreground".into();
    line.order_in_layer = -9;
    state.transformed = transformed;
    state.same_as = same_as;
    state
}

pub(super) fn project(repo: &Path, out: &Path) -> Result<PathBuf> {
    let project = out.join("fixture-project");
    let source = repo.join("assets/sprite-mask-2d");
    let inputs = ["meproject.ron", "assets/Textures/MaskSheet.png", "assets/Textures/MaskSheet.png.meta",
        "assets/Textures/FlatNormal.png", "assets/Textures/FlatNormal.png.meta", "assets/Tiles/Replay.tile.ron.meta"];
    for file in inputs {
        let path = project.join(file);
        fs::create_dir_all(path.parent().unwrap()).map_err(display)?;
        fs::copy(source.join(file), path).map_err(display)?;
    }
    let tile = fs::read_to_string(source.join("assets/Tiles/Replay.tile.ron")).map_err(display)?;
    let green = tile.replace("tint: (1.0, 0.0, 1.0, 1.0)", "tint: (0.0, 1.0, 0.0, 1.0)");
    if green == tile { return Err("expected the Replay tile's authored tint".into()); }
    fs::write(project.join("assets/Tiles/Replay.tile.ron"), green).map_err(display)?;
    project.canonicalize().map_err(display)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_renderer_2d_fixture_geometry() {
        let mut states = states();
        states.push(archived("before-save", true, None));
        for state in states {
            let scene = state.scene().unwrap();
            let persisted = scene.entities.iter().find(|row| row.stable_id == LINE).and_then(|row| row.line_renderer_2d.as_ref());
            assert_eq!(persisted, state.line.as_ref(), "{}", state.label);
            let geometry = persisted.unwrap().geometry().unwrap();
            if state.parent_active {
                assert_eq!(geometry.triangles.len() as u64, state.triangles, "{}", state.label);
            }
            if let Some(edges) = state.edges {
                assert_eq!(geometry.edge_count, edges, "{}", state.label);
            }
        }
    }
}
