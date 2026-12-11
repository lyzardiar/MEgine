use super::{MAIN, Path, Result, fs};
use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, SpriteSlice, bake_sprite_atlases};
use me_base::{SpriteDrawMode, SpriteTileMode};

pub(super) const PANEL_TEXTURE: &str = "assets/Panel.png";
pub(super) const PPU8_TEXTURE: &str = "assets/Panel8.png";
pub(super) const PIXEL_TEXTURE: &str = "assets/Pixel.png";
pub(super) const CORNERS_TEXTURE: &str = "assets/Corners.png";
pub(super) const INVALID_BORDER_TEXTURE: &str = "assets/InvalidBorder.png";
const NEIGHBOR: &str = "assets/Neighbor.png";
const ATLAS: &str = "assets/Probe.spriteatlas.ron";
const STARTUP: &str = "assets/AdaptiveTail.mscene.ron";

pub(super) fn write(project: &Path) -> Result {
    fs::create_dir_all(project.join("assets"))?;
    let panel = RgbaImage::from_fn(32, 24, |x, y| {
        if (8..24).contains(&x) && (4..16).contains(&y) {
            Rgba([24 + (x - 8) as u8 * 13, 50 + (y - 4) as u8 * 14, 20 + ((x + y) % 4) as u8 * 44, 255])
        } else { Rgba([255, 0, 255, 255]) }
    });
    for (path, ppu) in [(PANEL_TEXTURE, 1.0), (PPU8_TEXTURE, 8.0)] {
        panel.save(project.join(path))?;
        let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.pixels_per_unit = ppu;
        meta.sprite.filter_mode = SpriteFilterMode::Nearest;
        meta.sprite.next_slice_id = 2;
        meta.sprite.slices = vec![SpriteSlice { id: 1, name: "Panel".into(), rect_px: [8, 4, 16, 12], pivot: Some([0.25, 0.75]), border: Some([2.0, 3.0, 4.0, 1.0]) }];
        meta.write(&project.join(path))?;
    }
    for (path, size, color, border) in [
        (NEIGHBOR, [24, 22], [0, 255, 255, 255], [0.0; 4]),
        (PIXEL_TEXTURE, [1, 1], [183, 141, 53, 255], [0.0; 4]),
        (INVALID_BORDER_TEXTURE, [1, 1], [183, 141, 53, 255], [-1.0, 0.0, 0.0, 0.0]),
        (CORNERS_TEXTURE, [2, 2], [172, 194, 53, 255], [1.0; 4]),
    ] {
        RgbaImage::from_pixel(size[0], size[1], Rgba(color)).save(project.join(path))?;
        let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
        meta.sprite.pixels_per_unit = 1.0;
        meta.sprite.filter_mode = SpriteFilterMode::Nearest;
        meta.sprite.border = border;
        meta.write(&project.join(path))?;
    }
    let atlas = SpriteAtlas { padding_px: 0, entries: [(PANEL_TEXTURE, 1), (NEIGHBOR, 0)].into_iter().map(|(path, slice_id)| {
        let guid = AssetMeta::for_path(path, ImporterKind::Sprite).guid;
        SpriteAtlasEntry::Sprite { guid, path: path.into(), slice_id }
    }).collect(), ..Default::default() };
    atlas.write(&project.join(ATLAS))?;
    AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas).write(&project.join(ATLAS))?;
    bake_sprite_atlases(project, false)?;
    fs::write(project.join(MAIN), SCENE)?;
    AssetMeta::for_path(MAIN, ImporterKind::Scene).write(&project.join(MAIN))?;
    let mut scene = me_scene::load_scene_ron(&project.join(MAIN))?;
    let mut write_scene = |path: &str, size: [f32; 2], flip: bool| -> Result {
        let panel = scene.entities.iter_mut().find(|record| record.name == super::PANEL).and_then(|record| record.sprite.as_mut()).ok_or("missing fixture World Panel")?;
        panel.draw_mode = SpriteDrawMode::Tiled;
        panel.tile_mode = SpriteTileMode::Adaptive;
        panel.size = Some(size);
        panel.flip_x = flip;
        panel.flip_y = flip;
        me_scene::save_scene_ron(&project.join(path), &scene)?;
        AssetMeta::for_path(path, ImporterKind::Scene).write(&project.join(path))?;
        Ok(())
    };
    write_scene(STARTUP, [21.5, 14.0], false)?;
    write_scene("assets/AdaptiveMirrored.mscene.ron", [21.5, 16.5], true)?;
    let manifest = me_project::ProjectManifest { schema_version: me_project::SCHEMA_VERSION, name: scene.name, engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: STARTUP.into(), script_entry: String::new(), scenes: None };
    fs::write(project.join(me_project::PROJECT_FILE), ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())?)?;
    Ok(())
}

const SCENE: &str = r#"(
    schema_version: 4, name: "Sprite adaptive tiling", entities: [
        (stable_id: 1, name: "Camera", tag: "", parent_id: None, sibling_index: 1,
            translation: (0.0, 0.0, 10.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            camera: Some((projection: Orthographic, orthographic_size: 13.0, clear_flags: SolidColor,
                fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_color: (0.063, 0.063, 0.063, 1.0), active: true))),
        (stable_id: 2, name: "Painter Back", tag: "", parent_id: None, sibling_index: 2,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            sprite: Some((sprite_path: "assets/Panel.png", sprite_slice_id: 1, order_in_layer: -1, color: (1.0, 1.0, 1.0, 0.4)))),
        (stable_id: 3, name: "World Panel", tag: "", parent_id: None, sibling_index: 3,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            sprite: Some((sprite_path: "assets/Panel.png", sprite_slice_id: 1))),
        (stable_id: 4, name: "Painter Front", tag: "", parent_id: None, sibling_index: 4,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            sprite: Some((sprite_path: "assets/Panel.png", sprite_slice_id: 1, order_in_layer: 1, color: (1.0, 1.0, 1.0, 0.2)))),
        (stable_id: 5, name: "Canvas", tag: "", parent_id: None, sibling_index: 5,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), size_delta: (0.0, 0.0))),
            ui_canvas: Some((scale_mode: ConstantPixelSize, scale_factor: 1.0))),
        (stable_id: 6, name: "Canvas Image", tag: "", parent_id: Some(5), sibling_index: 6,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), anchored_position: (4.0, -4.0), size_delta: (31.0, 21.0))),
            ui_image: Some((sprite_path: "assets/Panel.png", sprite_slice_id: 1, draw_mode: Tiled))),
        (stable_id: 7, name: "New Sprite", tag: "", parent_id: None, sibling_index: 7,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
    ],
)"#;
