use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::Arc, time::Instant};

use me_app::{App, CorePlugin};
use me_asset::{AssetError, AssetMeta, CookedTexture, CookedTextureFormat, FontAssetIndex, ImporterKind, MipSlice};
use me_base::AssetGuid;
use me_audio::{AudioDeviceStatus, AudioEngine, AudioPlugin};
use me_ecs::{Mut, World};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, wgpu};
use me_platform::Vfs;
use me_render::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteRenderer, sprite_assets::{SpriteReference, VfsSpriteAssets}};
use me_scene::{UiImage, animation_2d::AnimationRuntime2D, scene_switch::RuntimePrefabRenderChanges};
use me_ui_bridge::{CanvasRuntime, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasView, CanvasViewport, GameUiBridgePlugin, begin_game_touches, publish_game_touch};
use winit::event::{DeviceId, Touch, TouchPhase};

use crate::{BootAssets, BootError, BootStage, ErrorCode, session, static_meshes::StaticMeshes};

const ANDROID_WINDOW: u64 = 1;
const ANDROID_VIEW: u64 = 1;

struct MeshTextures {
    index: crate::boot::MeshTextureIndex,
    bindings: me_scene::mesh_textures::runtime::Bindings,
    surface_shaders: me_scene::mesh_surface_shader::MountedBindings,
}

impl MeshTextures {
    fn sync(&mut self, world: &mut World, renderer: &mut SceneRenderer) -> Result<(), String> {
        self.surface_shaders.sync(world);
        if let Some(index) = self.index.for_world(world)? {
            self.bindings.sync_index(world, renderer, index)?;
        } else if world.component_id::<me_render::DecalProjector>().is_some() {
            self.bindings.apply(world);
        } else { return Ok(()); }
        me_scene::mesh_textures::runtime::refresh_extracted_mesh_textures(world);
        Ok(())
    }
}

pub(crate) struct Presentation {
    pub app: App,
    gpu: Arc<GpuDevice>,
    renderer: SceneRenderer,
    mesh_textures: MeshTextures,
    static_meshes: StaticMeshes,
    atlas: GlyphAtlas,
    sprites: SceneSprites,
    primitives: Vec<OrderedPrimitive>,
    contacts: CanvasTouchInput<DeviceId>,
    input_started: Instant,
    legacy_primary_touch: bool,
    safe_area: me_ui_bridge::SafeAreaInsets,
    audio_retry_attempted: bool,
    pub format: wgpu::TextureFormat,
    render_textures: me_ui_bridge::render_texture::RenderTextureFrame,
    render_texture_index: me_asset::RenderTextureAssetIndex,
}

type SceneSprites = HashMap<(Option<AssetGuid>, u32), HashMap<String, me_render::SpriteTexture>>;

impl Presentation {
    pub fn new(gpu: Arc<GpuDevice>, format: wgpu::TextureFormat, mut boot: BootAssets,
        apk: &me_platform::vfs_android::AndroidAssetMount, android: &android_activity::AndroidApp) -> Result<Self, BootError> {
        let mut app = App::new();
        let legacy_primary_touch = crate::jni_bridge::legacy_primary_touch(android);
        app.add_plugin(CorePlugin).add_plugin(me_render::RenderPlugin)
            .add_plugin(me_scene::camera_follow_2d::CameraFollow2DPlugin).add_plugin(GameUiBridgePlugin)
            .add_plugin(me_anim::AnimPlugin).add_plugin(me_vfx::ParticlePlugin2D).add_plugin(AudioPlugin::default());
        session::add_plugins(&mut app);
        let paths: Vec<_> = boot.index.files.iter().map(|entry| entry.vfs_path.clone()).collect();
        let vfs = &boot.vfs;
        let scene_error = |error: String| BootError::new(BootStage::SceneRestore, ErrorCode::SceneLoadFailed, error).at(&boot.index.startup_scene);
        let settings = me_asset::load_project_font_settings_from_vfs(&vfs).map_err(|error| scene_error(error.to_string()))?;
        let fonts = Arc::new(FontAssetIndex::from_vfs(&vfs, &paths).map_err(|error| scene_error(error.to_string()))?);
        let mut atlas = GlyphAtlas::new(&gpu, 2048);
        app.world.insert_resource(me_ui_bridge::CanvasFontAssets::new(fonts, settings, &gpu, &mut atlas));
        let entry = (!boot.project.script_entry.is_empty()).then(|| boot.project.script_entry.clone());
        let vfs = Arc::new(vfs.clone());
        session::restore(&mut app.world, &vfs, &boot.index.startup_scene)?;
        let render_texture_index = me_asset::RenderTextureAssetIndex::from_vfs(&vfs, &paths).map_err(|error| scene_error(error.to_string()))?;
        me_ui_bridge::render_texture::validate_player(&mut app.world, &render_texture_index).map_err(scene_error)?;
        crate::audio::bind(&mut app.world, &boot, apk)?;
        me_audio::begin_play_session(&mut app.world);
        app.world.init_resource::<RuntimePrefabRenderChanges>();
        session::install_storage(&mut app.world, &boot.index.startup_scene, android.internal_data_path().as_deref());
        app.world.insert_resource(me_script::android_permission_api::AndroidPermissionRuntime::new(
            std::mem::take(&mut boot.permissions), crate::permissions::Permissions(android.clone())));
        app.world.insert_resource(me_script::frame_pacing_api::FramePacingRuntime(boot.frame_pacing));
        session::begin(&mut app.world, Arc::clone(&vfs), &paths, &boot.index.startup_scene, entry)?;
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.begin_play(world));
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        me_physics::sync_bodies_and_colliders_2d(&mut app.world);

        tracing::info!(stage = "renderer_init", "Android startup progress");
        let mut renderer = SceneRenderer::new(Arc::clone(&gpu), format);
        me_scene::skinning_3d::preflight_mounted_skinning_3d(&mut app.world, Some(&mut renderer)).map_err(|issue| scene_error(issue.to_string()))?;
        let static_meshes = StaticMeshes::new(Arc::clone(&vfs), &mut app.world, &mut renderer).map_err(scene_error)?;
        tracing::info!(stage = "sprite_upload", "Android startup progress");
        let sprites = load_sprites(&mut app.world, &mut renderer, Arc::clone(&vfs), &paths, boot.texture_payload).map_err(scene_error)?;
        let mut mesh_textures = MeshTextures {
            surface_shaders: me_scene::mesh_surface_shader::MountedBindings::new(Arc::clone(&vfs), &paths),
            index: crate::boot::MeshTextureIndex::Pending(vfs, paths),
            bindings: Default::default(),
        };
        mesh_textures.sync(&mut app.world, &mut renderer).map_err(scene_error)?;
        Ok(Self { app, gpu, renderer, mesh_textures, static_meshes, atlas, sprites, primitives: Vec::new(), contacts: CanvasTouchInput::default(), input_started: Instant::now(),
            legacy_primary_touch, safe_area: Default::default(), audio_retry_attempted: false, format, render_textures: Default::default(), render_texture_index })
    }

    pub fn prepare_frame(&mut self, size: [u32; 2], dt: Option<f32>) -> Result<(), String> {
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        if let Some(mut viewport) = self.app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
            viewport.target_size = size;
            viewport.max_texture_side = limit;
        }
        if size[0] > 0 && size[1] > 0 {
            self.app.world.resource_mut::<ExtractedScene>().aspect = size[0] as f32 / size[1] as f32;
        }
        if let Some(dt) = dt {
            me_ui_bridge::submit_game_touch_input(&mut self.app.world);
            self.app.tick(dt);
            begin_game_touches(&mut self.app.world);
        } else { self.app.tick_edit_only(); }
        // A tick can spawn Prefabs. Refresh extraction only when their mesh bindings change.
        let static_changed = self.static_meshes.sync(&mut self.app.world, &mut self.renderer)?;
        let skin_changed = me_scene::skinning_3d::sync_mounted_skinning_3d(&mut self.app.world, Some(&mut self.renderer));
        if static_changed || skin_changed { self.app.tick_edit_only(); }
        // Publish texture and shader bindings before any offscreen or surface pass.
        self.mesh_textures.sync(&mut self.app.world, &mut self.renderer)
    }

    pub fn draw(&mut self, target: FrameTarget<'_>, dpr: f32) {
        let size = target.size;
        match self.audio().device_status() {
            AudioDeviceStatus::Hardware => self.audio_retry_attempted = false,
            AudioDeviceStatus::DeviceLost if !self.audio_retry_attempted => {
                self.audio_retry_attempted = true;
                if let Err(error) = self.audio().retry_audio_device() { tracing::warn!(%error, "AAudio retry failed; retaining MockBackend"); }
            }
            _ => {}
        }
        let viewport = CanvasViewport::from_target(size[0], size[1], dpr);
        let frame = self.app.world.resource::<me_app::Time>().frame_count;
        if let Some(mut pending) = self.app.world.get_resource_mut::<me_scene::PendingReflectionProbeRenders>() {
            for entity in pending.take() {
                self.renderer.request_reflection_probe_render(entity);
            }
        }
        let renderer = &mut self.renderer;
        let gpu = &self.gpu;
        let atlas = &mut self.atlas;
        let sprites = &self.sprites;
        let render_textures = &mut self.render_textures;
        let render_texture_index = &self.render_texture_index;
        let primitives = &mut self.primitives;
        let safe_area = self.safe_area;
        let max_texture_side = gpu.device.limits().max_texture_dimension_2d;
        self.app.world.resource_scope(|world, scene: Mut<ExtractedScene>| {
            renderer.step_realtime_reflection_probes(&scene);
            let resolve = |guid, path: &str, slice_id| {
                sprites.get(&(guid, slice_id)).and_then(|paths| paths.get(path)).copied()
            };
            render_textures.prepare(world, &scene, renderer, gpu, atlas,
                resolve, render_texture_index, frame, true, None, viewport);
            let view = CanvasView::from_extracted(ANDROID_VIEW, viewport, &scene, max_texture_side)
                .with_safe_area(safe_area, me_ui_bridge::ScreenOrientation::from_size(viewport.target_size));
            world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| { canvas.layout_frame(world, view); });
            let canvas = world.resource::<CanvasRuntime>();
            let frame = canvas.frame();
            primitives.clear();
            frame.prepare_font_atlas(gpu, atlas);
            frame.with_layout_text(|text| canvas.append_primitives(world, gpu, atlas, text, resolve, primitives));
            renderer.render_frame_with_draws(&scene, target,
                CanvasDraw { primitives, glyph_atlas: Some(atlas) });
        });
    }

    pub fn click_count(&self) -> u64 {
        let canvas = self.app.world.resource::<CanvasRuntime>();
        canvas.frame().nodes.iter().map(|node| u64::from(canvas.click_count(node.entity))).sum()
    }

    fn canvas_view(&self, viewport: CanvasViewport) -> CanvasView {
        CanvasView::from_extracted(ANDROID_VIEW, viewport, self.app.world.resource::<ExtractedScene>(), self.gpu.device.limits().max_texture_dimension_2d)
            .with_safe_area(self.safe_area, me_ui_bridge::ScreenOrientation::from_size(viewport.target_size))
    }

    pub fn resize_input(&mut self, size: [u32; 2], dpr: f32, [left, top, right, bottom]: [f32; 4]) {
        self.safe_area = me_ui_bridge::SafeAreaInsets { left, top, right, bottom };
        let view = self.canvas_view(CanvasViewport::from_target(size[0], size[1], dpr));
        self.app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| sync_input_view(world, &mut canvas, view));
    }

    pub fn touch(&mut self, event: Touch, size: [u32; 2], dpr: f32) {
        let phase = match event.phase {
            TouchPhase::Started => CanvasTouchPhase::Down,
            TouchPhase::Moved => CanvasTouchPhase::Move,
            TouchPhase::Ended => CanvasTouchPhase::Up,
            TouchPhase::Cancelled => CanvasTouchPhase::Cancel,
        };
        let key = CanvasTouchKey { window: ANDROID_WINDOW, device: event.device_id, raw_id: i128::from(event.id) };
        let point = [event.location.x as f32, event.location.y as f32];
        let can_admit = !self.legacy_primary_touch || self.contacts.active_count() == 0;
        let down_view = (can_admit && point.into_iter().zip(size).all(|(axis, size)| (0.0..size as f32).contains(&axis))).then_some(ANDROID_VIEW);
        let time = self.input_started.elapsed().as_millis() as u64;
        let Some(event) = self.contacts.ingest(key, phase, Some(point), time, down_view) else { return; };
        let consumed = event.view_id.is_some() && {
            let view = self.canvas_view(CanvasViewport::from_target(size[0], size[1], dpr));
            self.app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
                sync_input_view(world, &mut canvas, view);
                canvas.route_pointer(world, event.sample).consumed
            })
        };
        publish_game_touch(&mut self.app.world, event, consumed);
    }

    pub fn cancel_input(&mut self) {
        let time = self.input_started.elapsed().as_millis() as u64;
        let cancels = self.contacts.cancel_window(ANDROID_WINDOW, time);
        self.app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
        for event in cancels { publish_game_touch(&mut self.app.world, event, false); }
    }

    pub fn audio(&mut self) -> &mut AudioEngine { self.app.world.non_send_mut::<AudioEngine>().into_inner() }

    pub fn frame_pacing(&self) -> me_project::frame_pacing::ProjectFramePacing {
        self.app.world.resource::<me_script::frame_pacing_api::FramePacingRuntime>().0
    }

    pub fn suspend(&mut self) {
        self.cancel_input();
        self.audio().pause_session();
    }

    pub fn release_frame_targets(&mut self) {
        self.renderer.release_frame_targets();
        self.renderer.suspend_render_textures();
        self.render_textures.invalidate();
    }

    pub fn trim(&mut self) {
        self.primitives.shrink_to_fit();
        self.audio().trim_unused_clips();
    }
}

fn sync_input_view(world: &mut World, canvas: &mut CanvasRuntime, view: CanvasView) {
    if canvas.frame().view() != Some(view) {
        canvas.prepare_script_view(world, view, None);
        canvas.layout_frame(world, view);
    }
}

impl Drop for Presentation {
    fn drop(&mut self) {
        me_script::end_play_session(&mut self.app.world);
        me_audio::end_play_session(&mut self.app.world);
    }
}

fn load_sprites(world: &mut World, renderer: &mut SceneRenderer, vfs: Arc<Vfs>, paths: &[String],
    mut texture_payload: BTreeMap<String, String>) -> Result<SceneSprites, String> {
    let mut references: BTreeSet<_> = world.query::<&UiImage>().iter(world)
        .map(|image| SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id }).collect();
    references.extend(world.query::<&SpriteRenderer>().iter(world).filter(|sprite| sprite.enabled)
        .map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }));
    references.extend(world.resource::<AnimationRuntime2D>().assets().sprite_references().iter().cloned());
    references.retain(|reference| !reference.is_empty());
    if references.is_empty() && me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::references(world).is_empty() { return Ok(HashMap::new()); }

    let mut textures = BTreeMap::new();
    for path in paths {
        let Some(source) = path.strip_suffix(".meta") else { continue; };
        let cooked = texture_payload.remove(source).or_else(|| vfs.exists(source).then(|| source.to_owned()));
        let Some(cooked) = cooked else { continue; };
        let bytes = vfs.read_bytes(path).map_err(|error| error.to_string())?;
        if std::str::from_utf8(&bytes).is_ok_and(|text| ron::from_str::<AssetMeta>(text.trim_start_matches('\u{feff}'))
            .is_ok_and(|meta| meta.importer == ImporterKind::Sprite)) {
            textures.insert(source.to_owned(), cooked);
        }
    }
    let mut assets = VfsSpriteAssets::from_vfs(vfs, textures, decode_texture)?;
    me_ui_bridge::canvas_sprite_swap::CanvasSpriteSwapAssets::sync_with(world, |reference| {
        let sprite = assets.resolve(renderer, reference)?;
        renderer.bind_sprite_asset(sprite);
        Ok(sprite)
    });
    let mut loaded = SceneSprites::new();
    for reference in references {
        let sprite = assets.resolve(renderer, &reference)?;
        renderer.bind_sprite_asset(sprite);
        loaded.entry((reference.guid, reference.slice_id)).or_default().insert(reference.path, sprite.texture);
    }
    Ok(loaded)
}

fn decode_texture(bytes: &[u8]) -> Result<CookedTexture, AssetError> {
    if bytes.starts_with(b"MECOOK2R") { return me_asset::decode_cooked_texture_bytes(bytes); }
    let image = image::load_from_memory(bytes)?.into_rgba8();
    let (width, height) = image.dimensions();
    let data = image.into_raw();
    let byte_len = u32::try_from(data.len()).map_err(|_| AssetError::InvalidSprite("Sprite exceeds RGBA8 buffer length".into()))?;
    Ok(CookedTexture { width, height, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width, height, offset: 0, byte_len }], data })
}
