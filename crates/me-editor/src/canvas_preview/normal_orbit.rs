//! Importer preview scene, built from draft textures and the production Light2D frame.

use super::{AtlasPageTexture, SpriteStamp, sprite_stamp};
use crate::sprite_importer::normal_map::{Binding, Preview, PreviewMode};
use me_app::App;
use me_asset::{CookedTexture, CookedTextureFormat, MipSlice};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_gpu::QuadFilter;
use me_render::{Camera3D, CameraClearFlags, CameraProjection, ExtractedScene, Light2D, Light2DKind, SceneRenderer, SpriteRenderer, SpriteTexture};
use me_render::sprite_assets::LoadedSprite;
use std::path::{Path, PathBuf};

const AMBIENT: f32 = 0.08;
const ORBIT_RADIUS: f32 = 2.0;
const ORBIT_INTENSITY: f32 = 0.80;

#[derive(Default)]
pub(super) struct NormalPreview {
    texture: Option<(Option<PathBuf>, SpriteStamp, bool, AtlasPageTexture)>,
    scene: Option<OrbitScene>,
    show_orbit: bool,
}

struct OrbitScene {
    app: App,
    camera: Entity,
    point: Entity,
    sprite: Entity,
    guid: AssetGuid,
}

impl NormalPreview {
    pub(super) fn clear(&mut self) { *self = Self::default(); }

    pub(super) fn begin_frame(&mut self) { self.show_orbit = false; }

    pub(super) fn scene(&self) -> Option<&ExtractedScene> {
        if !self.show_orbit { return None; }
        self.scene.as_ref()?.app.world.get_resource::<ExtractedScene>()
    }

    pub(super) fn texture(&mut self, renderer: &mut SceneRenderer, path: Option<&Path>, display: bool) -> Option<AtlasPageTexture> {
        let stamp = path.map_or((None, None), sprite_stamp);
        if let Some((previous, old_stamp, old_display, image)) = &self.texture
            && previous.as_deref() == path && *old_stamp == stamp && *old_display == display
        { return Some(*image); }
        let rgba = match path {
            Some(path) => image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.into_rgba8(),
            None => image::RgbaImage::from_pixel(1, 1, image::Rgba([128, 128, 255, 255])),
        };
        let (width, height) = rgba.dimensions();
        let data = rgba.into_raw();
        let byte_len = u32::try_from(data.len()).ok()?;
        // The Normal tab shows source byte values on the display. Lighting uses the linear upload.
        let format = if display { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
        let cooked = CookedTexture { width, height, format, mips: vec![MipSlice { width, height, offset: 0, byte_len }], data };
        let previous = self.texture.as_ref().map(|(_, _, _, image)| image.texture);
        let image = renderer.upload_sprite_page(previous, &cooked).ok()?;
        self.texture = Some((path.map(Path::to_owned), stamp, display, image));
        Some(image)
    }

    pub(super) fn atlas_page(&mut self, renderer: &mut SceneRenderer, path: &Path) -> Option<AtlasPageTexture> {
        let stamp = sprite_stamp(path);
        if let Some((Some(previous), old_stamp, true, image)) = &self.texture && previous == path && *old_stamp == stamp { return Some(*image); }
        let mut cooked = me_asset::load_cooked_texture(path).ok()?;
        if cooked.format != CookedTextureFormat::Rgba8Unorm { return None; }
        cooked.format = CookedTextureFormat::Rgba8Srgb;
        let previous = self.texture.as_ref().map(|(_, _, _, image)| image.texture);
        let image = renderer.upload_sprite_page(previous, &cooked).ok()?;
        self.texture = Some((Some(path.to_owned()), stamp, true, image));
        Some(image)
    }

    pub(super) fn orbit(&mut self, renderer: &mut SceneRenderer, preview: &Preview, binding: &Binding, image: AtlasPageTexture, filter: QuadFilter, size: [f32; 2]) {
        let normal = binding.path().filter(|_| binding.usable()).and_then(|path| self.texture(renderer, Some(path), false));
        let scene = self.scene.get_or_insert_with(OrbitScene::new);
        scene.prepare(renderer, preview, image, normal, filter, size);
        self.show_orbit = true;
    }
}

impl OrbitScene {
    fn new() -> Self {
        let guid = AssetGuid::from_hash(b"me-editor importer orbit preview");
        let mut app = App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(me_render::RenderPlugin);
        let sprite = app.world.spawn(SpriteRenderer { sprite_guid: Some(guid), ..Default::default() }).id();
        let camera = app.world.spawn((LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)), me_ecs::WorldTransform::IDENTITY, Camera3D {
            projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor, clear_color: [0.16, 0.17, 0.19, 1.0], ..Default::default()
        })).id();
        app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: AMBIENT, shadows_enabled: false, ..Default::default() });
        let point = app.world.spawn(Light2D { kind: Light2DKind::Point, intensity: ORBIT_INTENSITY, inner_radius: 3.5, outer_radius: 4.5, shadows_enabled: false,
            ..Default::default() }).id();
        Self { app, camera, point, sprite, guid }
    }

    fn prepare(&mut self, renderer: &mut SceneRenderer, preview: &Preview, image: AtlasPageTexture, normal: Option<AtlasPageTexture>, filter: QuadFilter, [w, h]: [f32; 2]) {
        let units = image.size.into_iter().max().unwrap_or(1).max(1) as f32 / 2.0;
        let [width, height] = image.size;
        let sprite = |image: AtlasPageTexture| SpriteTexture { texture: image.texture, texture_size: image.size,
            rect_px: [0, 0, image.size[0], image.size[1]], pixels_per_unit: units, filter, ..Default::default() };
        let key = me_asset::SpriteKey { guid: self.guid, slice_id: 0 };
        renderer.bind_sprite_asset(LoadedSprite { key, texture: sprite(image) });
        renderer.bind_sprite_normal_asset(key, normal.map(sprite));
        let aspect = (w / h.max(1.0)).clamp(0.25, 4.0);
        let scale = ((w - 20.0).max(1.0) / width as f32).min((h - 20.0).max(1.0) / height as f32);
        let half_height = h / (2.0 * scale * units);
        let world = &mut self.app.world;
        world.get_mut::<Camera3D>(self.camera).unwrap().orthographic_size = half_height;
        let (sin, cos) = preview.angle.to_radians().sin_cos();
        world.get_mut::<LocalTransform>(self.point).unwrap().translation = [ORBIT_RADIUS * cos, ORBIT_RADIUS * sin, 0.0];
        world.get_mut::<Light2D>(self.point).unwrap().height = preview.height;
        world.get_mut::<SpriteRenderer>(self.sprite).unwrap().normal_scale = if normal.is_some() { 1.0 } else { 0.0 };
        world.resource_mut::<ExtractedScene>().aspect = aspect;
        self.app.tick_edit_only();
    }
}

pub(super) fn mode(state: &crate::state::EditorState, path: &Path, is_editor: bool) -> PreviewMode {
    if !is_editor && crate::sprite_importer::is_sprite(state, path) { state.sprite_normal_preview.mode } else { PreviewMode::Albedo }
}
