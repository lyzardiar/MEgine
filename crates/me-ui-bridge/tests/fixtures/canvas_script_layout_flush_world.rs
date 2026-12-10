use me_base::AssetGuid;
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, World};
use me_scene::{CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, LayoutGroupKind, LayoutPadding, LinearLayout, RectTransform, SceneName,
    UiCanvas, UiLayoutElement, UiLayoutGroup, UiText};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};
use me_ui::ShapedTextMetrics;
use std::sync::Arc;

pub const PATH: &str = "canvas_script_layout_flush.js";
pub const BEHAVIOR: &str = include_str!("canvas_script_layout_flush.js");
pub const PICK: [f32; 2] = [64.0, 62.0];

pub struct Scene {
    pub canvas: Entity,
    pub text: Entity,
    pub other: Entity,
    pub footer: Entity,
    pub runner: Entity,
    pub rollback_runner: Entity,
}

struct Source;

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        assert_eq!(path, PATH);
        let executable_js = format!("export default {BEHAVIOR};");
        let content_blake3 = *blake3::hash(executable_js.as_bytes()).as_bytes();
        Ok(LoadedScriptModule {
            module_specifier: path.into(), executable_js, content_blake3,
            #[cfg(not(target_arch = "wasm32"))]
            source_map_v3: None,
        })
    }
}

pub fn install(world: &mut World, mut options: ScriptSessionOptions) {
    #[cfg(target_arch = "wasm32")]
    {
        let namespace = js_sys::eval(&format!("({{ default: {BEHAVIOR} }})")).unwrap();
        let mut modules = me_script::WebJsModules::default();
        modules.insert(PATH, Source.load(None, PATH).unwrap().content_blake3, namespace).unwrap();
        world.insert_non_send(modules);
    }
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(world, options).unwrap();
}

pub fn phase(world: &mut World, runner: Entity, phase: u32) {
    me_script::call_canvas_entity_click(world, runner, phase);
    let diagnostics = world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(diagnostics.is_empty(), "CLF phase {phase}: {:?}", diagnostics.iter().map(|log| log.formatted_message()).collect::<Vec<_>>());
    assert_eq!(world.get::<LocalTransform>(runner).unwrap().translation_vec().x, (phase + 1) as f32, "CLF phase {phase} did not commit its marker");
}

pub fn measure(display: &str, width: Option<f32>) -> ShapedTextMetrics {
    let group = 40.0;
    let gap = 8.0;
    let natural = if display == "AA AA" { group * 2.0 + gap } else { 20.0 };
    let lines = if display == "AA AA" && width.is_some_and(|width| width < natural) { 2 } else { display.lines().count() };
    ShapedTextMetrics {
        width: if display == "AA AA" && lines == 2 { group } else { natural },
        height: lines as f32 * 20.0, line_height: 20.0, line_count: lines, ..Default::default()
    }
}

pub fn spawn(world: &mut World) -> Scene {
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() };
    let canvas = world.spawn((UiCanvas { pixel_perfect: false, ..Default::default() }, scaler)).id();
    let canvas_b = world.spawn((UiCanvas { pixel_perfect: false, sorting_order: 1, ..Default::default() }, scaler)).id();
    let top_left = [0.0, 1.0];
    let p = child(world, canvas, "P", rect([10.0, 220.0], [120.0, 0.0], top_left, 0.0));
    world.entity_mut(p).insert((
        UiLayoutGroup {
            padding: LayoutPadding { left: 10.0, right: 10.0, top: 8.0, bottom: 8.0 },
            kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 6.0, ..Default::default() }),
            ..Default::default()
        },
        ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() },
    ));
    let r = child(world, p, "R", rect([0.0; 2], [100.0, 0.0], top_left, 0.0));
    world.entity_mut(r).insert((
        SiblingIndex(0),
        UiLayoutElement { min_width: Some(100.0), preferred_width: Some(100.0), ..Default::default() },
        UiLayoutGroup {
            padding: LayoutPadding { left: 4.0, right: 4.0, top: 4.0, bottom: 4.0 },
            kind: LayoutGroupKind::Horizontal(LinearLayout { spacing: 4.0, ..Default::default() }),
            ..Default::default()
        },
    ));
    let icon = child(world, r, "icon", rect([0.0; 2], [12.0; 2], top_left, 0.0));
    world.entity_mut(icon).insert((
        SiblingIndex(0),
        UiLayoutElement { min_width: Some(12.0), preferred_width: Some(12.0), preferred_height: Some(12.0), ..Default::default() },
    ));
    let text = child(world, r, "T", rect([0.0; 2], [76.0, 0.0], [0.25, 0.75], 0.0));
    world.entity_mut(text).insert((
        SiblingIndex(1),
        UiLayoutElement { min_width: Some(76.0), preferred_width: Some(76.0), ..Default::default() },
        UiText { text: "A".into(), font_size: 18.0, line_height_scale: 1.0, raycast_target: true, ..Default::default() },
    ));
    let footer = child(world, p, "F", rect([0.0; 2], [100.0, 12.0], top_left, 0.0));
    world.entity_mut(footer).insert((
        SiblingIndex(1),
        UiLayoutElement { min_width: Some(100.0), preferred_width: Some(100.0), preferred_height: Some(12.0), ..Default::default() },
    ));
    let other = child(world, canvas_b, "S", rect([200.0, 100.0], [60.0, 0.0], top_left, 0.0));
    world.entity_mut(other).insert((
        ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() },
        UiText { text: "A".into(), font_size: 18.0, line_height_scale: 1.0, ..Default::default() },
    ));
    let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2);
    let runner = world.spawn((LocalTransform::default(), slots.clone())).id();
    let rollback_runner = world.spawn((LocalTransform::default(), slots)).id();
    Scene { canvas, text, other, footer, runner, rollback_runner }
}

fn rect(position: [f32; 2], size: [f32; 2], pivot: [f32; 2], rotation_degrees: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0; 2], anchor_max: [0.0; 2], anchored_position: position, size_delta: size, pivot, rotation_degrees }
}

fn child(world: &mut World, parent: Entity, name: &str, rect: RectTransform) -> Entity {
    world.spawn((ParentEntity(parent), SceneName(name.into()), rect)).id()
}
