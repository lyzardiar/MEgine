//! Authoring components through ECS extraction and the production sRGB Game render target.
#![cfg(not(target_arch = "wasm32"))]

use me_app::{App, CorePlugin};
use me_asset::{AssetMeta, CookedTexture, CookedTextureFormat, ImporterKind, MipSlice, SpriteKey};
use me_base::{AssetGuid, SpriteDrawMode, Vec3};
use me_ecs::tilemap::{CellCoord, Grid2D, TileRef, Tilemap};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::sprite_assets::LoadedSprite;
use me_render::{
    Camera3D, CameraClearFlags, CameraProjection, ExtractedScene, Light2D, Light2DKind, RenderPlugin, SceneRenderer,
    ShadowCaster2D, ShadowShape2D, SpriteRenderer, SpriteTexture,
};
use me_scene::tilemap_physics::{TilemapPhysicsPlugin, set_tilemap_physics_project};
use std::fs;

const SIZE: u32 = 128;

struct Scene {
    app: App,
    renderer: SceneRenderer,
    light: Entity,
    floor: Entity,
}

impl Scene {
    fn new() -> Self {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless GPU adapter");
        let renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn((
            Camera3D {
                projection: CameraProjection::Orthographic,
                orthographic_size: 4.0,
                clear_flags: CameraClearFlags::SolidColor,
                clear_color: [0.0, 0.0, 0.0, 1.0],
                ..Default::default()
            },
            LocalTransform::from_translation(Vec3::Z * 10.0),
            WorldTransform::IDENTITY,
        ));
        let floor = app
            .world
            .spawn(SpriteRenderer {
                draw_mode: SpriteDrawMode::Sliced,
                size: Some([8.0; 2]),
                order_in_layer: 10,
                ..Default::default()
            })
            .id();
        app.world.spawn(Light2D {
            kind: Light2DKind::Global,
            intensity: 0.25,
            ..Default::default()
        });
        let light = app
            .world
            .spawn(Light2D {
                inner_radius: 8.0,
                outer_radius: 8.0,
                intensity: 0.75,
                ..Default::default()
            })
            .id();
        Self {
            app,
            renderer,
            light,
            floor,
        }
    }

    fn position_light(&mut self, x: f32, y: f32) {
        self.app
            .world
            .get_mut::<LocalTransform>(self.light)
            .unwrap()
            .translation = [x, y, 0.0];
    }

    fn frame(&mut self) -> Vec<u8> {
        self.app.tick(0.0);
        self.renderer
            .render_headless_capture(self.app.world.resource::<ExtractedScene>(), SIZE, SIZE)
            .unwrap()
            .0
    }

    fn texture(&mut self, width: u32, height: u32, color: [u8; 4], format: CookedTextureFormat) -> SpriteTexture {
        let data = color.repeat((width * height) as usize);
        let page = self
            .renderer
            .upload_sprite_page(
                None,
                &CookedTexture {
                    width,
                    height,
                    format,
                    mips: vec![MipSlice {
                        width,
                        height,
                        offset: 0,
                        byte_len: data.len() as u32,
                    }],
                    data,
                },
            )
            .unwrap();
        SpriteTexture {
            texture: page.texture,
            texture_size: page.size,
            rect_px: [0, 0, width, height],
            pixels_per_unit: 1.0,
            ..Default::default()
        }
    }
}

#[track_caller]
fn gray(frame: &[u8], [x, y]: [u32; 2], expected_linear: f32) {
    let i = ((y * SIZE + x) * 4) as usize;
    let rgba = &frame[i..i + 4];
    let expected = ((1.055 * expected_linear.powf(1.0 / 2.4) - 0.055) * 255.0).round() as u8;
    assert!(
        rgba[..3].iter().all(|value| value.abs_diff(expected) <= 2) && rgba[3] == 255,
        "pixel ({x}, {y}) was {rgba:?}, expected {expected} sRGB from linear {expected_linear}"
    );
}

#[test]
fn polygon_near_edge_projects_to_the_correct_side_in_game_pixels() {
    let mut scene = Scene::new();
    scene.app.world.spawn(ShadowCaster2D {
        shape: ShadowShape2D::Polygon {
            vertices: vec![[-1.0, 0.0], [1.0, 0.0], [1.0, 2.0], [-1.0, 2.0]],
        },
        ..Default::default()
    });
    scene.position_light(0.0, 1.0e-7);
    let inside = scene.frame();
    gray(&inside, [64, 96], 0.25);
    gray(&inside, [88, 112], 0.25);
    gray(&inside, [64, 48], 1.0);
    scene.position_light(0.0, -1.0e-7);
    let outside = scene.frame();
    gray(&outside, [64, 96], 1.0);
    gray(&outside, [64, 16], 0.25);
}

#[test]
fn concave_polygon_keeps_an_open_notch_lit_and_projects_its_two_arms() {
    let mut scene = Scene::new();
    scene.position_light(0.0, 0.5);
    let wall = scene
        .app
        .world
        .spawn(ShadowCaster2D {
            shape: ShadowShape2D::Polygon {
                vertices: vec![
                    [-2.0, -1.5],
                    [2.0, -1.5],
                    [2.0, 1.5],
                    [1.0, 1.5],
                    [1.0, -0.5],
                    [-1.0, -0.5],
                    [-1.0, 1.5],
                    [-2.0, 1.5],
                ],
            },
            ..Default::default()
        })
        .id();
    let open = scene.frame();
    gray(&open, [64, 56], 1.0); // notch
    gray(&open, [64, 24], 1.0); // beyond the mouth
    gray(&open, [24, 56], 0.25);
    gray(&open, [104, 56], 0.25);
    gray(&open, [88, 56], 1.0); // inside the right arm
    scene.app.world.get_mut::<ShadowCaster2D>(wall).unwrap().self_shadows = true;
    let filled = scene.frame();
    gray(&filled, [64, 56], 1.0);
    gray(&filled, [64, 24], 1.0);
    gray(&filled, [88, 56], 0.25);
}

#[test]
fn sprite_bounds_projects_the_offset_texture_pivot_in_game_pixels() {
    let mut scene = Scene::new();
    scene.position_light(-2.0, 0.5);
    let key = SpriteKey {
        guid: AssetGuid::from_hash(b"offset shadow caster"),
        slice_id: 3,
    };
    let texture = scene.texture(1, 2, [255; 4], CookedTextureFormat::Rgba8Srgb);
    scene.renderer.bind_sprite_asset(LoadedSprite {
        key,
        texture: SpriteTexture {
            pivot: [0.0; 2],
            ..texture
        },
    });
    let wall = scene
        .app
        .world
        .spawn((
            SpriteRenderer {
                sprite_guid: Some(key.guid),
                sprite_slice_id: key.slice_id,
                ..Default::default()
            },
            ShadowCaster2D {
                shape: ShadowShape2D::SpriteBounds,
                ..Default::default()
            },
        ))
        .id();
    let bounds = scene.frame();
    gray(&bounds, [104, 24], 0.25);
    gray(&bounds, [104, 88], 1.0);
    scene.app.world.get_mut::<ShadowCaster2D>(wall).unwrap().shape = ShadowShape2D::Polygon {
        vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 2.0], [0.0, 2.0]],
    };
    let reference = scene.frame();
    assert!(
        reference == bounds,
        "offset SpriteBounds and explicit local polygon have different shadow masks"
    );
}

#[test]
fn point_height_changes_normal_response_across_radial_falloff_and_partial_shadow() {
    let mut scene = Scene::new();
    let key = SpriteKey {
        guid: AssetGuid::from_hash(b"normal-lit receiver"),
        slice_id: 1,
    };
    let albedo = scene.texture(8, 8, [255; 4], CookedTextureFormat::Rgba8Srgb);
    let normal = scene.texture(8, 8, [128, 128, 255, 255], CookedTextureFormat::Rgba8Unorm);
    scene.renderer.bind_sprite_asset(LoadedSprite { key, texture: albedo });
    scene.app.world.entity_mut(scene.floor).insert(SpriteRenderer {
        sprite_guid: Some(key.guid),
        sprite_slice_id: key.slice_id,
        order_in_layer: 10,
        ..Default::default()
    });
    scene.app.world.spawn(ShadowCaster2D {
        shape: ShadowShape2D::Rect {
            size: [0.2, 2.0],
            offset: [1.2, 0.0],
        },
        ..Default::default()
    });
    {
        let mut point = scene.app.world.get_mut::<Light2D>(scene.light).unwrap();
        point.inner_radius = 1.0;
        point.outer_radius = 3.0;
        point.falloff_exponent = 2.0;
        point.shadow_strength = 0.5;
    }
    for mapped in [false, true] {
        scene.renderer.bind_sprite_normal(key, mapped.then_some(normal));
        for height in [0.25, 4.0] {
            scene.app.world.get_mut::<Light2D>(scene.light).unwrap().height = height;
            let frame = scene.frame();
            for (pixel_x, transmission) in [(72, 1.0), (32, 1.0), (96, 0.5), (120, 0.5)] {
                let x = (pixel_x as f32 + 0.5 - 64.0) / 16.0;
                let y = -0.5 / 16.0;
                let t = ((x.hypot(y) - 1.0) / 2.0).clamp(0.0, 1.0);
                let radial = (1.0 - t * t * (3.0 - 2.0 * t)).powi(2);
                let direction = Vec3::new(-x, -y, height).normalize();
                let n = Vec3::new(1.0 / 255.0, 1.0 / 255.0, 1.0).normalize();
                let cosine = if mapped { n.dot(direction).max(0.0) } else { 1.0 };
                gray(&frame, [pixel_x, 64], 0.25 + 0.75 * radial * transmission * cosine);
            }
        }
    }
}

#[test]
fn tilemap_solid_cell_hole_and_reopened_gate_cast_distinct_game_pixels() {
    // Index just the fixture's real SolidCell asset. No renderer tile texture is required to cast.
    let folder = std::env::temp_dir().join(format!("me-tile-shadow-pixels-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    struct Project(std::path::PathBuf);
    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let project = Project(folder);
    fs::create_dir(project.0.join("assets")).unwrap();
    let tile_path = "assets/Wall.tile.ron";
    let path = project.0.join(tile_path);
    fs::write(
        &path,
        include_bytes!("../../../assets/lighting-2d-mvp/Tiles/Wall.tile.ron"),
    )
    .unwrap();
    let meta = AssetMeta::for_path(tile_path, ImporterKind::Tile);
    meta.write(&path).unwrap();
    let tile = TileRef {
        tile_guid: meta.guid,
        tile_path: tile_path.into(),
    };

    let mut scene = Scene::new();
    scene.app.add_plugin(TilemapPhysicsPlugin);
    set_tilemap_physics_project(&mut scene.app.world, &project.0, 1);
    let grid = scene
        .app
        .world
        .spawn((Grid2D::default(), LocalTransform::IDENTITY))
        .id();
    let mut map = Tilemap::default();
    map.sorting_layer = "Background".into();
    for y in -2_i32..=2 {
        for x in -2_i32..=2 {
            if x.abs() == 2 || y.abs() == 2 {
                map.set_tile(CellCoord::new(x, y), Some(tile.clone())).unwrap();
            }
        }
    }
    let ring = scene
        .app
        .world
        .spawn((
            map,
            ParentEntity(grid),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            ShadowCaster2D {
                shape: ShadowShape2D::TilemapSolidCells,
                ..Default::default()
            },
        ))
        .id();
    scene.position_light(0.5, 0.25);
    let inside = scene.frame();
    gray(&inside, [72, 60], 1.0); // cavity
    gray(&inside, [104, 60], 1.0); // right-hand solid
    gray(&inside, [120, 60], 0.25); // behind the right-hand solid

    scene.app.world.get_mut::<ShadowCaster2D>(ring).unwrap().self_shadows = true;
    let self_shadow = scene.frame();
    gray(&self_shadow, [72, 60], 1.0);
    gray(&self_shadow, [104, 60], 0.25);
    gray(&self_shadow, [120, 60], 0.25);

    scene.position_light(-3.5, 0.25);
    let outside = scene.frame();
    gray(&outside, [8, 60], 1.0);
    gray(&outside, [72, 60], 0.25);
    scene
        .app
        .world
        .get_mut::<Tilemap>(ring)
        .unwrap()
        .set_tile(CellCoord::new(-2, 0), None)
        .unwrap();
    let open_gate = scene.frame();
    gray(&open_gate, [72, 60], 1.0);
    gray(&open_gate, [104, 60], 0.25);
}
