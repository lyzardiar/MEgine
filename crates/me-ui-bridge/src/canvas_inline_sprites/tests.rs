use super::*;
use crate::{CanvasA11y, CanvasA11yHostState, CanvasFontAssets, CanvasLinkCancelReason, CanvasMaskAssets, CanvasPointerEvent, CanvasPointerSample,
    CanvasPrimitive, CanvasRuntime, CanvasViewport, PointerAction};
use me_asset::{AssetMeta, FontAssetIndex, ImporterKind, SpriteAssetIndex, SpriteAtlasCatalog, bake_sprite_atlases};
use me_gpu::{GlyphAtlas, GpuDevice, OrderedPrimitive, OrderedQuad, wgpu};
use me_platform::MouseButton::Left;
use me_project::ProjectFontSettings;
use me_render::{CanvasDraw, ExtractedScene};
use me_scene::{CanvasGroup, ContentFitMode, ContentSizeFitter, RectTransform, UiImage, UiInputField, UiMask, format::restore_scene_snapshot};
use me_scene_importer::load_scene_ron;
use me_ui::{TextEngine, UiRect};
use std::{fs, sync::{Arc, atomic::{AtomicU64, Ordering}}};

const BG: [u8; 4] = [20, 24, 32, 255];
const CYAN: [u8; 4] = [0, 224, 255, 255];
const SPRITE: &str = "assets/Sprites/Geometry.png";
static NEXT_PROJECT: AtomicU64 = AtomicU64::new(0);

#[path = "overflow_tests.rs"]
mod overflow;
#[path = "overflow_replay_tests.rs"]
mod overflow_replay;

struct Project(PathBuf);

impl Project {
    fn copy() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let project = Self(root.join(format!("tmp/docs-artifacts/canvas-inline-bridge/{}-{}", std::process::id(), NEXT_PROJECT.fetch_add(1, Ordering::Relaxed))));
        let fixture = root.join("assets/canvas-text-inline-sprites");
        for path in ["meproject.ron", SPRITE, "assets/Sprites/Geometry.png.meta", "assets/Sprites/Inline.spriteatlas.ron", "assets/Sprites/Inline.spriteatlas.ron.meta"] {
            let dst = project.0.join(path);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            fs::copy(fixture.join(path), dst).unwrap();
        }
        project
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

struct Harness {
    gpu: Arc<GpuDevice>,
    renderer: SceneRenderer,
    glyphs: GlyphAtlas,
    text: TextEngine,
    fonts: CanvasFontAssets,
    project: Project,
    assets: Option<Result<SpriteAssets, String>>,
}

impl Harness {
    fn new() -> Self {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut glyphs = GlyphAtlas::new(&gpu, 512);
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-font-assets");
        let index = Arc::new(FontAssetIndex::scan(&fonts).unwrap());
        let project_fonts = ProjectFontSettings::load_state(&fonts).for_runtime().0;
        let fonts = CanvasFontAssets::new(index, project_fonts, &gpu, &mut glyphs);
        let renderer = SceneRenderer::new(Arc::clone(&gpu), wgpu::TextureFormat::Rgba8UnormSrgb);
        Self { gpu, renderer, glyphs, text: TextEngine::new(), fonts, project: Project::copy(), assets: None }
    }

    fn load(&mut self, scene: &str, viewport: CanvasViewport) -> (World, CanvasRuntime, HashMap<u64, Entity>) {
        let (mut world, ids) = load_scene(scene);
        world.insert_resource(self.fonts.clone());
        self.sync(&mut world);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, viewport);
        (world, runtime, ids)
    }

    fn sync(&mut self, world: &mut World) {
        CanvasInlineSpriteAssets::sync(world, &mut self.renderer, &mut self.assets, &self.project.0, None);
    }

    fn capture(&mut self, world: &World, runtime: &CanvasRuntime, [width, height]: [u32; 2]) -> Vec<u8> {
        let bg = BG.map(|value| f32::from(value) / 255.0);
        let mut primitives = vec![OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, width as f32, height as f32], bg, 0.0, None))];
        runtime.append_primitives(world, &self.gpu, &mut self.glyphs, &mut self.text, |_, _, _| None, &mut primitives);
        self.renderer.render_headless_capture_with_draws(&ExtractedScene::default(), width, height,
            CanvasDraw { primitives: &primitives, glyph_atlas: Some(&self.glyphs) }).unwrap().0
    }
}

fn load_scene(scene: &str) -> (World, HashMap<u64, Entity>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../assets/canvas-text-inline-sprites/assets/scenes/{scene}.mscene.ron"));
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &load_scene_ron(&path).unwrap());
    (world, ids)
}

fn pixel(bytes: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    bytes[i..i + 4].try_into().unwrap()
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> UiRect { UiRect { x, y, width, height } }

fn route(runtime: &mut CanvasRuntime, world: &mut World, action: PointerAction, point: [f32; 2]) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: 0, action, position: Some(point), time: 1 })
}

fn labels(world: &World, runtime: &CanvasRuntime) -> Vec<String> {
    CanvasA11y::default().sync(runtime, world, CanvasA11yHostState::OPERABLE).nodes.iter()
        .map(|(_, node)| node.label().unwrap_or_default().to_owned()).collect()
}

fn metrics(world: &World, runtime: &CanvasRuntime, entity: Entity) -> crate::CanvasTextFrameMetrics {
    let draws = runtime.draw_commands(world, |_, _, _| None);
    let draw = draws.iter().find(|draw| draw.entity == entity && matches!(draw.primitive, CanvasPrimitive::Text { .. })).unwrap();
    runtime.frame().text_command_metrics(draw).unwrap()
}

#[test]
fn canvas_inline_sprites_is01_to_is05_offscreen() {
    let mut h = Harness::new();
    let project = h.project.0.clone();
    let manifests = bake_sprite_atlases(&project, false).unwrap();
    let index = SpriteAssetIndex::scan(&project).unwrap();
    let page = SpriteAtlasCatalog::open(&project, &index).unwrap().page_path(&manifests[0], 0).unwrap();
    let source = project.join(SPRITE);
    let sidecar = AssetMeta::sidecar_path(&source);
    let original_meta = fs::read(&sidecar).unwrap();
    let page_backup = page.with_extension("held");

    for size @ [width, height] in [[320, 180], [640, 360]] {
        let view = CanvasViewport::from_target(width, height, 1.0);
        let (mut world, mut runtime, ids) = h.load("InlineMixed", view);
        let text = ids[&21];
        world.entity_mut(text).insert(ContentSizeFitter { enabled: true, horizontal_fit: ContentFitMode::PreferredSize, vertical_fit: ContentFitMode::PreferredSize });
        runtime.layout_frame(&mut world, view);
        let mixed = metrics(&world, &runtime, text);
        let control = metrics(&world, &runtime, ids[&22]);
        let preferred = mixed.preferred.unwrap();
        assert_eq!([preferred.preferred_width, preferred.preferred_height], [61.0, 24.0]);
        assert_eq!(mixed.lines[0].baseline, 18.0);
        assert_eq!(mixed.lines[0].baseline, control.lines[0].baseline);
        assert_eq!(mixed.target_rect, rect(40.0, 40.0, 61.0, 24.0));
        let probe = runtime.frame().inline_sprite_probes(&world, text).next().unwrap();
        let placement = probe.placement.clone();
        assert_eq!(placement.rect, rect(75.0, 46.0, 16.0, 12.0));
        assert!(matches!(&probe.sample.unwrap().state, InlineSpriteState::Ready { sampling: SpriteSampling::Atlas(_), .. }));
        assert_eq!(labels(&world, &runtime), ["A中 金币B"]);
        let draws = runtime.draw_commands(&world, |_, _, _| None);
        let draw = draws.iter().find(|draw| draw.entity == text).unwrap();
        let mut bounds = Vec::new();
        runtime.frame().emit_command_text_quads(&world, &h.gpu, &mut h.glyphs, draw, &mut Vec::new(), |quad| bounds.extend(quad.canvas_coverage_bounds()));
        assert_eq!(bounds.len(), 4);
        assert_eq!(bounds[2], [75.0, 46.0, 91.0, 58.0]);
        let image = h.capture(&world, &runtime, size);
        assert_eq!(pixel(&image, width, 76, 47), CYAN);
        assert_eq!(pixel(&image, width, 82, 52), BG);

        world.get_mut::<UiText>(text).unwrap().color = [1.0, 0.0, 0.0, 0.5];
        world.entity_mut(ids[&20]).insert(CanvasGroup { alpha: 0.5, ..Default::default() });
        runtime.layout_frame(&mut world, view);
        let alpha = pixel(&h.capture(&world, &runtime, size), width, 76, 47);
        world.get_mut::<UiText>(text).unwrap().color = [1.0, 1.0, 1.0, 0.25];
        world.get_mut::<CanvasGroup>(ids[&20]).unwrap().alpha = 1.0;
        runtime.layout_frame(&mut world, view);
        assert_eq!(alpha, pixel(&h.capture(&world, &runtime, size), width, 76, 47));
        assert!(alpha.into_iter().zip([16u8, 122, 140, 255]).all(|(actual, expected)| actual.abs_diff(expected) <= 1), "0.25 composite Alpha: {alpha:?}");

        let (mut world, mut runtime, ids) = h.load("InlineWrap", view);
        let text = ids[&21];
        world.entity_mut(text).insert(ContentSizeFitter { enabled: true, horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::PreferredSize });
        runtime.layout_frame(&mut world, view);
        let wrap = metrics(&world, &runtime, text);
        let preferred = wrap.preferred.unwrap();
        assert_eq!([preferred.preferred_width, preferred.preferred_height], [61.0, 48.0]);
        assert_eq!(wrap.target_rect, rect(40.0, 40.0, 45.0, 48.0));
        assert_eq!(wrap.lines.iter().map(|line| (line.width, line.baseline)).collect::<Vec<_>>(), [(30.0, 18.0), (26.0, 42.0)]);
        assert_eq!(runtime.frame().inline_sprite_probes(&world, text).next().unwrap().placement.rect, rect(40.0, 70.0, 16.0, 12.0));
        let image = h.capture(&world, &runtime, size);
        assert_eq!(pixel(&image, width, 41, 71), CYAN);
        assert_eq!(pixel(&image, width, 76, 47), BG);
        let (world, runtime, ids) = h.load("InlineTall", view);
        let tall = metrics(&world, &runtime, ids[&21]);
        assert_eq!(tall.lines[0].baseline, 25.0);
        assert_eq!(tall.preferred.unwrap().preferred_height, 31.0);

        let (mut world, mut runtime, ids) = h.load("InlineLink", view);
        let (clip, button, text) = (ids[&19], ids[&20], ids[&21]);
        let segments = runtime.frame().text_link_segments(text).to_owned();
        assert_eq!(segments.iter().map(|segment| segment.rect).collect::<Vec<_>>(), [rect(40.0, 40.0, 36.0, 24.0), rect(40.0, 64.0, 10.0, 24.0)]);
        let hole = [67.0, 52.0];
        let before = h.capture(&world, &runtime, size);
        assert_eq!(pixel(&before, width, 67, 52), BG);
        assert!(runtime.frame().hit_test_text_link([51.0, 70.0]).is_none());
        assert!(route(&mut runtime, &mut world, PointerAction::Press(Left), hole).link_click.is_none());
        let click = route(&mut runtime, &mut world, PointerAction::Release(Left), hole).link_click.unwrap();
        assert_eq!((click.link_id.as_str(), click.count, runtime.click_count(button)), ("reward", 1, 0));
        assert_eq!(labels(&world, &runtime), ["中金币A"]);

        let before_alt = h.capture(&world, &runtime, size);
        world.get_mut::<UiText>(text).unwrap().inline_sprite_bindings[0].alt.clear();
        runtime.layout_frame(&mut world, view);
        assert_eq!(labels(&world, &runtime), ["中A"]);
        assert!(h.capture(&world, &runtime, size) == before_alt, "decorative alt changed offscreen pixels");
        assert_eq!(runtime.frame().text_link_segments(text), segments);
        world.get_mut::<UiText>(text).unwrap().inline_sprite_bindings[0].alt = "金币".into();
        runtime.layout_frame(&mut world, view);

        let initial = runtime.frame().inline_sprite_probes(&world, text).next().unwrap();
        let link_box = initial.placement.clone();
        let mut generation = initial.sample.unwrap().generation;
        assert!(route(&mut runtime, &mut world, PointerAction::Press(Left), hole).link_click.is_none());
        fs::rename(&page, &page_backup).unwrap();
        h.sync(&mut world);
        runtime.layout_frame(&mut world, view);
        let fallback = runtime.frame().inline_sprite_probes(&world, text).next().unwrap();
        assert_eq!(fallback.placement, &link_box);
        assert!(fallback.sample.unwrap().generation > generation);
        generation = fallback.sample.unwrap().generation;
        assert!(matches!(&fallback.sample.unwrap().state, InlineSpriteState::Ready { sampling: SpriteSampling::SourceFallback { .. }, .. }));
        assert_eq!(pixel(&h.capture(&world, &runtime, size), width, 61, 47), CYAN);

        let mut meta = AssetMeta::read(&source, SPRITE, ImporterKind::Sprite).unwrap();
        meta.sprite.slices.retain(|slice| slice.id != 1);
        meta.write(&source).unwrap();
        h.sync(&mut world);
        runtime.layout_frame(&mut world, view);
        let missing = runtime.frame().inline_sprite_probes(&world, text).next().unwrap();
        assert!(matches!(&missing.sample.unwrap().state, InlineSpriteState::Missing { .. }));
        assert!(missing.sample.unwrap().generation > generation);
        generation = missing.sample.unwrap().generation;
        assert_eq!(missing.placement, &link_box);
        assert_eq!(runtime.frame().text_link_segments(text), segments);
        assert_eq!(labels(&world, &runtime), ["中金币A"]);
        let image = h.capture(&world, &runtime, size);
        assert_eq!(pixel(&image, width, 60, 52), [255; 4]);
        assert_eq!(pixel(&image, width, 61, 52), BG);
        assert_eq!(pixel(&image, width, 67, 52), BG);
        let click = route(&mut runtime, &mut world, PointerAction::Release(Left), hole).link_click.unwrap();
        assert_eq!((click.link_id.as_str(), click.count, runtime.click_count(button)), ("reward", 2, 0));

        fs::write(&sidecar, &original_meta).unwrap();
        fs::rename(&page_backup, &page).unwrap();
        h.sync(&mut world);
        runtime.layout_frame(&mut world, view);
        let restored = runtime.frame().inline_sprite_probes(&world, text).next().unwrap();
        assert!(restored.sample.unwrap().generation > generation);
        assert!(matches!(&restored.sample.unwrap().state, InlineSpriteState::Ready { sampling: SpriteSampling::Atlas(_), .. }));
        assert_eq!(restored.placement, &link_box);
        assert_eq!(runtime.frame().text_link_segments(text), segments);
        assert_eq!(pixel(&h.capture(&world, &runtime, size), width, 61, 47), CYAN);

        let mut meta = AssetMeta::read(&source, SPRITE, ImporterKind::Sprite).unwrap();
        meta.guid = AssetMeta::for_path("wrong.png", ImporterKind::Sprite).guid;
        meta.write(&source).unwrap();
        h.sync(&mut world);
        assert!(matches!(&runtime.frame().inline_sprite_probes(&world, text).next().unwrap().sample.unwrap().state, InlineSpriteState::Missing { .. }));
        fs::write(&sidecar, &original_meta).unwrap();

        route(&mut runtime, &mut world, PointerAction::Press(Left), hole);
        world.get_mut::<RectTransform>(clip).unwrap().size_delta[0] = 15.0;
        runtime.layout_frame(&mut world, view);
        let cancels = runtime.take_pointer_cancels();
        assert_eq!(cancels.iter().filter_map(|event| event.link_cancel.as_ref()).map(|cancel| cancel.reason).collect::<Vec<_>>(), [CanvasLinkCancelReason::ClippedOrMovedOut]);
        assert!(route(&mut runtime, &mut world, PointerAction::Release(Left), hole).link_click.is_none());

        world.get_mut::<RectTransform>(clip).unwrap().size_delta[0] = 80.0;
        world.get_mut::<RectTransform>(button).unwrap().size_delta = [40.0, 24.0];
        world.entity_mut(button).insert((UiImage { sprite_path: SPRITE.into(), sprite_slice_id: 1, ..Default::default() },
            UiMask { show_mask_graphic: false, ..Default::default() }));
        h.sync(&mut world);
        assert!(CanvasMaskAssets::sync(&mut world, &mut h.renderer, &mut h.assets, &project));
        runtime.layout_frame(&mut world, view);
        let image = h.capture(&world, &runtime, size);
        assert_eq!(pixel(&image, width, 61, 47), BG);
        assert_eq!(pixel(&image, width, 73, 47), CYAN);
        assert!(runtime.frame().hit_test_text_link([61.0, 47.0]).is_none());
        assert!(runtime.frame().hit_test_text_link([73.0, 47.0]).is_some());
        println!("{width}x{height} IS-01～05: 61x24 / 61x48, baseline 18/42/25, alpha={alpha:?}, transparent hole clicked once per gesture, image mask and recovery passed");
    }
}

#[test]
fn canvas_inline_sprites_input_value_preedit_mirror_and_password_are_literal() {
    let view = CanvasViewport::from_target(320, 180, 1.0);
    let (mut world, ids) = load_scene("InlineInputs");
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let mirror = world.spawn((me_ecs::ParentEntity(ids[&20]), me_scene::SceneName("ValueEcho".into()),
        world.get::<RectTransform>(ids[&21]).unwrap().clone(), world.get::<UiText>(ids[&21]).unwrap().clone())).id();
    for id in [21, 31] { world.get_mut::<UiText>(ids[&id]).unwrap().auto_size.enabled = true; }
    world.get_mut::<UiInputField>(ids[&20]).unwrap().on_value_changed = me_scene::InputTextBinding::SyncText { target_name: "ValueEcho".into(), prefix: String::new() };
    runtime.layout_frame(&mut world, view);
    assert!(runtime.set_input_focus(&mut world, Some(ids[&20])));
    runtime.route_ime(&mut world, crate::CanvasImeEvent::Preedit("<sprite=coin>", None), 1);
    for id in [21, 31] { assert_eq!(runtime.frame().auto_sized_font_size(ids[&id]), None); }
    for entity in [ids[&21], ids[&31], mirror] {
        assert!(runtime.frame().text_semantics(entity).is_none());
        assert_eq!(runtime.frame().inline_sprite_probes(&world, entity).count(), 0);
    }
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    assert!(draws.iter().any(|draw| draw.entity == ids[&21] && matches!(draw.primitive, CanvasPrimitive::Text { text, rich: None, .. } if text.contains("<sprite=coin>"))));
    assert!(draws.iter().any(|draw| draw.entity == mirror && matches!(draw.primitive, CanvasPrimitive::Text { text: "<sprite=coin>", rich: None, .. })));
    let password_state = runtime.input_state(&world, ids[&30]).unwrap();
    let mask = password_state.mask.unwrap();
    assert!(password_state.committed_text.is_none());
    assert!(draws.iter().any(|draw| draw.entity == ids[&31] && matches!(draw.primitive, CanvasPrimitive::Text { text, rich: None, .. }
        if text.chars().count() == "<sprite=coin>".len() && text.chars().all(|ch| ch == mask))));
    let mut a11y = CanvasA11y::default();
    let snapshot = a11y.sync(&runtime, &world, CanvasA11yHostState::OPERABLE);
    assert!(snapshot.nodes.iter().all(|(_, node)| node.label().is_none_or(|label| !label.contains("coin") && !label.contains("金币"))));
    let (_, password) = snapshot.nodes.iter().find(|(_, node)| node.role() == accesskit::Role::PasswordInput).unwrap();
    assert_eq!(password.value(), None);
    assert_eq!(password.label(), Some("密码"));
}

#[test]
fn canvas_inline_sprites_preserve_the_rich_text_opt_in() {
    let binding = me_scene::InlineSpriteBinding { key: "coin".into(), alt: "金币".into(), ..Default::default() };
    let mut text = UiText { text: "<link=reward><sprite=coin></link>".into(), inline_sprites_enabled: true, inline_sprite_bindings: vec![binding], ..Default::default() };
    let parsed = crate::canvas_font::parse_canvas_text(&text).unwrap();
    assert_eq!(parsed.semantic_text(), "<link=reward>金币</link>");
    assert!(parsed.links().is_empty());
    text.rich_text = true;
    let parsed = crate::canvas_font::parse_canvas_text(&text).unwrap();
    assert_eq!(parsed.semantic_text(), "金币");
    assert_eq!(parsed.links()[0].char_range, 0..1);
    text.inline_sprites_enabled = false;
    let parsed = crate::canvas_font::parse_canvas_text(&text).unwrap();
    assert_eq!(parsed.semantic_text(), "<sprite=coin>");
    assert!(parsed.inline_sprites().is_empty());
}
