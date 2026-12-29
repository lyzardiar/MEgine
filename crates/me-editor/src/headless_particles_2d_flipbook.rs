//! Offscreen acceptance for the fixed-step flipbook fixtures.

use crate::{compositor::EditorCompositor, controls::EditorInputController, particle_preview, state::{EditorState, GameAspect}};
use image::RgbaImage;
use me_app::{App, Time};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, bake_sprite_atlases};
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{CanvasDraw, EventSourceSummary, FrameDebugCaptureInput, FrameDebugTarget, RenderPipelineAsset};
use me_scene::{SceneName, TransactionLog, capture_scene_document};
use me_ui::{UiRect, paint::{PaintOutput, ViewportSlotRect}};
use me_vfx::{ParticleRuntime2D, ParticleSystem2D};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Component, Path, PathBuf}, sync::Arc};

mod ui;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/particles-2d-flipbook";
const LEGACY: &str = "assets/particles-2d/scenes/Main.mscene.ron";
const ARTIFACTS: &str = "tmp/docs-artifacts/testing-batches/particles-2d-flipbook";
const STRIP: &str = "assets/particles-2d-flipbook/Textures/FlipbookStrip.png";
const ATLAS: &str = "assets/particles-2d-flipbook/Flipbook.spriteatlas.ron";
const SIZE: [u32; 2] = [320, 180];
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };

#[derive(Clone, Deserialize)]
struct Expected {
    indices: BTreeMap<String, Option<Vec<u8>>>,
    samples: Vec<(u32, u32, u8, u8, u8, u8, u8)>,
    capacity: Option<[u64; 5]>,
    ordinals: Option<Vec<u64>>,
}

type Matrix = BTreeMap<String, BTreeMap<u64, Expected>>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let flag = "--verify-particles-2d-flipbook";
    let index = args.iter().position(|arg| arg == flag)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{flag} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("expected --verify-particles-2d-flipbook <out>")?.clone();
        std::thread::Builder::new().name("particle-flipbook-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "particle flipbook verification thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, message: impl Into<String>) -> Result { if condition { Ok(()) } else { Err(message.into().into()) } }

fn scene(name: &str) -> PathBuf { Path::new(PACK).join("scenes").join(format!("{name}.mscene.ron")) }

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?.canonicalize()?;
    let evidence = root.join(ARTIFACTS);
    let output = std::path::absolute(output)?;
    let output = output.strip_prefix(std::env::current_dir()?).map(|relative| root.join(relative)).unwrap_or(output);
    require(output.starts_with(&evidence) && output != evidence && !output.components().any(|part| part == Component::ParentDir),
        format!("output must be a new directory below {ARTIFACTS}"))?;
    let parent = output.parent().ok_or("missing output parent")?;
    let ancestor = parent.ancestors().find(|directory| directory.exists()).ok_or("missing artifact ancestor")?;
    require(ancestor.canonicalize()? == ancestor, "artifact directory redirects outside the expected path")?;
    fs::create_dir_all(parent)?;
    fs::create_dir(&output)?;
    let matrix: Matrix = serde_json::from_slice(&fs::read(root.join(PACK).join("contract.json"))?)?;
    let base = output.join("base");
    let repack = output.join("padding8");
    let authoring = output.join("authoring");
    let missing = output.join("missing-slice");
    let fallback = output.join("missing-page");
    let legacy = output.join("legacy");
    for project in [&base, &repack, &missing, &authoring] {
        for folder in ["Textures", "scenes"] {
            crate::headless_canvas::copy_fixture(&root.join(PACK).join(folder), &project.join(PACK).join(folder))?;
        }
        for file in [PathBuf::from(ATLAS), AssetMeta::sidecar_path(Path::new(ATLAS))] { fs::copy(root.join(&file), project.join(file))?; }
    }
    fs::create_dir_all(legacy.join(LEGACY).parent().unwrap())?;
    for file in [PathBuf::from(LEGACY), AssetMeta::sidecar_path(Path::new(LEGACY))] { fs::copy(root.join(&file), legacy.join(file))?; }
    let missing_strip = missing.join(STRIP);
    let mut meta = AssetMeta::read(&missing_strip, STRIP, ImporterKind::Sprite)?;
    let before = meta.sprite.slices.len();
    meta.sprite.slices.retain(|slice| slice.id != 2);
    require(meta.sprite.slices.len() + 1 == before, "fault injection must remove exactly slice #2")?;
    meta.write(&missing_strip)?;
    let manifests = bake_sprite_atlases(&base, false)?;
    require(manifests.len() == 1 && manifests[0].pages.len() == 2, "B needs a baked sRGB page and a baked linear page")?;

    // Exercise real Draw Call segmentation regardless of the adapter's texture-array support.
    let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() })?;
    Arc::get_mut(&mut gpu).ok_or("GPU unexpectedly shared before setup")?.caps.supports_bindless_textures = false;
    let adapter = gpu.adapter.get_info();
    let mut editor = Editor::new(&base, gpu.clone())?;
    let mut cases = Vec::new();
    let mut run = |name: &str, result: Result| {
        let error = result.err().map(|error| error.to_string());
        println!("Particle Flipbook {name}: {}", error.as_deref().unwrap_or("passed"));
        cases.push(json!({"name":name, "passed":error.is_none(), "error":error}));
    };
    for name in ["LifetimeLoop", "CapacityPhase", "EmptySlotSolid", "EmptyTable"] {
        run(name, editor.matrix(name, &matrix[name], &output, "base"));
    }
    run("A preview replay and save/reopen", Editor::new(&authoring, gpu.clone())?.preview_replay());
    run("C2 local missing slice and warning dedup", Editor::new(&missing, gpu.clone())?.missing_slice(&output));
    run("C3 repack while paused and missing page fallback", repack_matrix(&repack, &fallback, &gpu, &matrix["LifetimeLoop"], &output));
    run("C4 legacy single Sprite save/reopen", Editor::new(&legacy, gpu.clone())?.legacy(&output));
    for (name, gate) in ui::GATES {
        run(name, gate(&mut Editor::new(&authoring, gpu.clone())?, &missing));
    }
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed;
    write_json(&output.join("summary.json"), &json!({"passed":passed, "failed":failed, "cases":cases,
        "engine_version":me_project::ENGINE_VERSION, "build_id":me_project::BUILD_ID,
        "adapter":{"name":adapter.name, "backend":format!("{:?}", adapter.backend)}, "size":SIZE, "format":"Rgba8UnormSrgb"}))?;
    require(failed == 0, format!("{failed} Editor checks failed; see summary.json"))
}

fn write_json(path: &Path, value: &Value) -> Result { Ok(fs::write(path, serde_json::to_vec_pretty(value)?)?) }

struct Editor {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    input: EditorInputController,
    ui_size: [f32; 2],
}

impl Editor {
    fn new(project: &Path, gpu: Arc<GpuDevice>) -> Result<Self> {
        let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
        require(format!("{:?}", target.format) == "Rgba8UnormSrgb", "unexpected Editor capture format")?;
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.show_grid = false;
        state.show_gizmos = false;
        state.console_auto_clear.play = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        require(app.world.resource::<Time>().fixed_step_seconds() == 1.0 / 60.0, "fixture requires exactly 60 Hz")?;
        let mut editor = Self { app, state, compositor, gpu, input: EditorInputController::default(), ui_size: [1600.0, 900.0] };
        editor.layout(350.0);
        Ok(editor)
    }

    fn open(&mut self, relative: &Path) -> Result {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
        self.state.open_scene_document(&self.state.project_root.join(relative), &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        self.state.scene_is_2d = true;
        self.state.cam_target = me_base::Vec3::ZERO;
        self.state.cam_distance = 4.5 / 0.45;
        self.app.tick_edit_only();
        Ok(())
    }

    fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, label)| (label.0 == name).then_some(entity)).ok_or_else(|| format!("missing emitter {name}"))?;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    fn save_reopen(&mut self, relative: &Path, legacy: bool) -> Result {
        let path = self.state.project_root.join(relative);
        let sidecar = AssetMeta::sidecar_path(&path);
        let meta = fs::read(&sidecar)?;
        let name = self.state.active_scene_name.trim_end_matches(".mscene.ron").to_owned();
        let doc = capture_scene_document(&mut self.app.world, &name);
        self.state.save_current_scene(&mut self.app);
        require(self.state.console_logs.iter().any(|entry| entry.message.starts_with("Saved scene ->")), "Editor did not save the scene")?;
        require(me_scene::load_scene_ron(&path)? == doc, "saved author document differs from the snapshot")?;
        self.open(relative)?;
        let reopened = capture_scene_document(&mut self.app.world, &name);
        require(doc == reopened && fs::read(sidecar)? == meta && !self.state.scene_dirty, "save/reopen changed the author component or its sidecar")?;
        require(!legacy || !fs::read_to_string(path)?.contains("flipbook:"), "legacy save inserted flipbook fields")
    }

    fn config(&self) -> Result<ParticleSystem2D> {
        let entity = self.state.selected.ok_or("missing selection")?;
        self.app.world.get::<ParticleSystem2D>(entity).cloned().ok_or_else(|| "selected entity has no particles".into())
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn game(&mut self, frame: u64) -> Result<(RgbaImage, BTreeMap<String, Value>)> {
        require(self.state.is_playing && self.app.world.resource::<Time>().frame_count == frame, format!("Editor did not reach F{frame}"))?;
        let (image, stats) = self.compositor.capture_game_with_particles(&mut self.app, &mut self.state, SLOT)?;
        let mut rows = BTreeMap::new();
        let simulation = self.app.world.resource::<ParticleRuntime2D>().simulation();
        for draw in stats {
            let name = &self.app.world.get::<SceneName>(draw.entity).ok_or("unnamed emitter")?.0;
            let config = self.app.world.get::<ParticleSystem2D>(draw.entity).ok_or("emitter config disappeared")?;
            let quads = simulation.quads(draw.entity.to_bits());
            let indices = config.flipbook.is_active().then(|| quads.iter().map(|quad| quad.frame_index).collect::<Vec<_>>());
            let ordinals = quads.iter().map(|quad| quad.ordinal).collect::<Vec<_>>();
            let stats = draw.stats;
            let [first, last] = draw.alive_ordinals.map_or([None; 2], |ordinals| ordinals.map(Some));
            require(rows.insert(name.clone(), json!({"seed":draw.seed, "requested":stats.requested, "spawned":stats.spawned,
                "expired":stats.expired, "dropped_capacity":stats.dropped_capacity, "alive":stats.alive, "quads":draw.quads,
                "first_ordinal":first, "last_ordinal":last, "frame_indices":indices, "ordinals":ordinals})).is_none(), format!("duplicate emitter {name}"))?;
        }
        Ok((image, rows))
    }

    fn frame(&mut self, frame: u64, output: &Path, label: &str) -> Result<(RgbaImage, BTreeMap<String, Value>)> {
        let (image, rows) = self.game(frame)?;
        require(image.dimensions() == (320, 180), "unexpected capture size")?;
        image.save(output.join(format!("{label}.png")))?;
        write_json(&output.join(format!("{label}.json")), &json!({"frame":frame, "emitters":rows}))?;
        Ok((image, rows))
    }

    fn matrix(&mut self, name: &str, frames: &BTreeMap<u64, Expected>, output: &Path, variant: &str) -> Result {
        self.open(&scene(name))?;
        self.state.enter_play_mode(&mut self.app);
        let mut previous = 0;
        let warnings = |state: &EditorState| state.console_logs.iter().filter(|entry| entry.level == "WARN").count();
        let initial_warnings = warnings(&self.state);
        for (&frame, expected) in frames {
            for _ in previous..frame { self.state.step_play_frame(&mut self.app); }
            let label = format!("{variant}-{name}-f{frame}");
            let (image, rows) = self.frame(frame, output, &label)?;
            require(rows.len() == expected.indices.len(), format!("{label}: emitter count changed"))?;
            for (emitter, indices) in &expected.indices {
                let actual = rows.get(emitter).ok_or_else(|| format!("{label}: no {emitter} draw stats"))?;
                require(actual["frame_indices"] == json!(indices), format!("{label}/{emitter}: frame_indices={}", actual["frame_indices"]))?;
                if emitter.ends_with("_Capacity") {
                    let counters = ["requested", "spawned", "expired", "dropped_capacity", "alive"].map(|key| actual[key].as_u64());
                    require(expected.capacity.map(|values| values.map(Some)) == Some(counters) && actual["ordinals"] == json!(expected.ordinals),
                        format!("{label}/{emitter}: wrong capacity or request ordinal behavior"))?;
                }
            }
            for &(x, y, r, g, b, a, tolerance) in &expected.samples { pixel(&image, [x, y], [r, g, b, a], tolerance)?; }
            if name == "CapacityPhase" && matches!(frame, 2..=4) { self.split_batches(frame, output)?; }
            previous = frame;
        }
        if name == "EmptySlotSolid" || name == "EmptyTable" {
            let expected = usize::from(name == "EmptyTable");
            require(warnings(&self.state) == initial_warnings + expected, format!("{name}: expected {expected} new WARN entries"))?;
        }
        self.state.exit_play_mode(&mut self.app);
        Ok(())
    }

    fn split_batches(&mut self, frame: u64, output: &Path) -> Result {
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id: 2, rect: SLOT });
        let (_, _, game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        let (game, _, _) = game.ok_or("missing Game frame for batch evidence")?;
        let session = self.compositor.scene_renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: SIZE,
            format: OffscreenCaptureTarget::new(&self.gpu, SIZE[0], SIZE[1]).format, scene: &game,
            canvas: CanvasDraw { primitives: self.compositor.canvas.primitives(2), glyph_atlas: Some(&self.compositor.glyph_atlas) }, overlay: None }, None)?;
        let report = session.report();
        require(report.bindless_slots_per_page == 1, "batch probe requires single-slot bindings")?;
        let project = &self.state.project_root;
        let atlas = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project)?)?;
        let mut result = BTreeMap::new();
        for name in ["SortOldest_Emitter", "SortYoungest_Emitter"] {
            let entity = self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, label)| label.0 == name).ok_or("missing painter emitter")?.0;
            let batches = report.events.iter().flat_map(|event| event.quad_sources.iter().filter_map(move |span| {
                if span.entity_bits != entity.to_bits() { return None; }
                let EventSourceSummary::QuadBatch { texture_page, .. } = event.source else { return None; };
                let key = me_asset::SpriteKey { guid: span.sprite_guid?, slice_id: span.sprite_slice_id };
                Some((event.event_id, texture_page, span.instances, key))
            })).map(|(event, page, span, key)| {
                let (_, entry) = atlas.lookup(key).ok_or("draw provenance is absent from the baked atlas")?;
                Ok((event, page, span, key.slice_id, entry.page_index))
            }).collect::<Result<Vec<_>>>()?;
            let slices = if name == "SortOldest_Emitter" { [frame as u32, frame as u32 - 1] } else { [frame as u32 - 1, frame as u32] };
            require(batches.len() == 2 && [batches[0].3, batches[1].3] == slices && batches[0].0 < batches[1].0
                && batches[0].1 != batches[1].1 && batches[0].4 != batches[1].4
                && batches.iter().all(|batch| batch.2.1 == batch.2.0 + 1), format!("{name} F{frame}: invalid cross-page Draw order {batches:?}"))?;
            result.insert(name, batches);
        }
        write_json(&output.join(format!("batch-f{frame}.json")), &json!({"bindless_slots_per_page":report.bindless_slots_per_page, "batches":result}))
    }

    fn missing_slice(&mut self, output: &Path) -> Result {
        self.open(&scene("MissingSliceLoop"))?;
        self.state.enter_play_mode(&mut self.app);
        let mut previous = 0;
        for (frame, index, color, warnings) in [(1, 0, [255, 0, 0, 255], 0), (2, 1, [237, 0, 237, 255], 2),
            (3, 2, [0, 0, 255, 255], 2), (6, 1, [237, 0, 237, 255], 2)] {
            for _ in previous..frame { self.state.step_play_frame(&mut self.app); }
            let (image, rows) = self.frame(frame, output, &format!("missing-slice-f{frame}"))?;
            require(rows["MissingSlice_Emitter"]["frame_indices"] == json!([index]), format!("C2 F{frame}: incorrect frame index"))?;
            pixel(&image, [80, 90], color, 1)?;
            if matches!(frame, 2 | 6) {
                pixel(&image, [79, 90], [56, 0, 56, 255], 1)?;
                pixel(&image, [160, 90], [0, 0, 255, 255], 0)?;
            }
            if frame == 2 {
                require(rows["MixedSlots_Emitter"]["frame_indices"] == json!([1, 0]), "C2 did not include valid and missing slots in one emitter")?;
                pixel(&image, [40, 130], [255, 0, 0, 255], 0)?;
                let [r, g, b, a] = image.get_pixel(60, 130).0;
                require(r == b && r >= 55 && g == 0 && a == 255, "C2 mixed emitter did not draw its missing slot")?;
            }
            let count = self.state.console_logs.iter().filter(|entry| entry.level == "WARN" && (entry.message.contains("#2") || entry.message.contains("frames[1]") || entry.message.contains("slice ID 2"))).count();
            require(count == warnings, format!("C2 F{frame}: got {count} missing-slice warnings, expected {warnings}"))?;
            previous = frame;
        }
        self.state.exit_play_mode(&mut self.app);
        self.missing_rebind()
    }

    fn legacy(&mut self, output: &Path) -> Result {
        let path = Path::new(LEGACY);
        self.open(path)?;
        let original = self.state.project_root.join(path);
        let preserved = original.with_file_name("Original.mscene.ron");
        fs::copy(&original, &preserved)?;
        let mut sidecar = AssetMeta::read(&original, LEGACY, ImporterKind::Scene)?;
        sidecar.guid = me_base::AssetGuid::from_hash(b"particles-2d-flipbook/legacy/Original");
        sidecar.write(&preserved)?;
        for variant in ["legacy-original", "legacy-reopened"] {
            self.state.enter_play_mode(&mut self.app);
            for frame in 0..=10 {
                if frame > 0 { self.state.step_play_frame(&mut self.app); }
                let (image, rows) = self.frame(frame, output, &format!("{variant}-f{frame}"))?;
                require(rows.values().all(|row| row["frame_indices"].is_null()), "legacy diagnostic gained frame_indices")?;
                if variant == "legacy-reopened" {
                    let label = format!("legacy-original-f{frame}");
                    let prior = image::open(output.join(format!("{label}.png")))?.into_rgba8();
                    let metrics: Value = serde_json::from_slice(&fs::read(output.join(format!("{label}.json")))?)?;
                    require(image == prior && json!(rows) == metrics["emitters"], format!("legacy save/reopen changed F{frame}"))?;
                }
            }
            self.state.exit_play_mode(&mut self.app);
            if variant == "legacy-original" { self.save_reopen(path, true)?; }
        }
        self.legacy_toggle()
    }
}

fn pixel(image: &RgbaImage, [x, y]: [u32; 2], expected: [u8; 4], tolerance: u8) -> Result {
    let actual = image.get_pixel(x, y).0;
    require(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= tolerance), format!("pixel ({x},{y}): {actual:?}, expected {expected:?} ±{tolerance}"))
}

fn repack_matrix(project: &Path, fallback: &Path, gpu: &Arc<GpuDevice>, frames: &BTreeMap<u64, Expected>, output: &Path) -> Result {
    let mut sources = vec![AssetMeta::sidecar_path(&project.join(ATLAS))];
    for folder in ["scenes", "Textures"] {
        for file in fs::read_dir(project.join(PACK).join(folder))? { sources.push(file?.path()); }
    }
    let before = sources.into_iter().map(|path| Ok((fs::read(&path)?, path))).collect::<Result<Vec<_>>>()?;
    let old = bake_sprite_atlases(project, false)?;
    let old_pages = baked_pages(project, &old)?;
    let mut editor = Editor::new(project, gpu.clone())?;
    editor.open(&scene("LifetimeLoop"))?;
    editor.select("Cycle2Loop_Emitter")?;
    editor.seek(3)?;
    let paused = editor.preview_snapshot()?;
    let path = project.join(ATLAS);
    let mut atlas = SpriteAtlas::load(&path)?;
    require(atlas.padding_px == 2, "expected source atlas padding 2")?;
    atlas.padding_px = 8;
    fs::write(path, ron::ser::to_string_pretty(&atlas, ron::ser::PrettyConfig::default())?)?;
    let new = bake_sprite_atlases(project, false)?;
    require(old[0].content_key != new[0].content_key && old[0].entries[0].content_rect_px != new[0].entries[0].content_rect_px, "repack retained old content key or UV placement")?;
    require(editor.preview_snapshot()? == paused && !editor.state.scene_dirty, "repack changed paused F3, seed, pixels or dirty flag")?;
    let frames = frames.range(1..=4).map(|(&f, case)| (f, case.clone())).collect();
    editor.matrix("LifetimeLoop", &frames, output, "padding8")?;
    crate::headless_canvas::copy_fixture(project, fallback)?;
    for page in old_pages.into_iter().chain(baked_pages(project, &new)?) {
        fs::remove_file(fallback.join(page.strip_prefix(project)?))?;
    }
    let mut editor = Editor::new(fallback, gpu.clone())?;
    editor.matrix("LifetimeLoop", &frames, output, "missing-page")?;
    for (bytes, path) in before {
        require(fs::read(&path)? == bytes && fs::read(fallback.join(path.strip_prefix(project)?))? == bytes, format!("C3 changed {}", path.display()))?;
    }
    for variant in ["padding8", "missing-page"] {
        for frame in 1..=4 {
            let label = format!("LifetimeLoop-f{frame}.png");
            require(image::open(output.join(format!("base-{label}")))?.into_rgba8()
                == image::open(output.join(format!("{variant}-{label}")))?.into_rgba8(), format!("C3 {variant} changed F{frame} pixels"))?;
        }
    }
    editor.fallback_ui()
}



fn baked_pages(project: &Path, manifests: &[me_asset::SpriteAtlasManifest]) -> Result<Vec<PathBuf>> {
    let catalog = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project)?)?;
    manifests.iter().flat_map(|manifest| manifest.pages.iter().map(move |page| (manifest, page)))
        .map(|(manifest, page)| catalog.page_path(manifest, page.page_index).ok_or_else(|| "missing atlas page path".into())).collect()
}
