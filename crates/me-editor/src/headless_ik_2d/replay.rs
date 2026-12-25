//! Authoring checks share the real pointer and key routing used by offscreen skinning replay.
#[path = "gestures.rs"]
mod gestures;
#[path = "lifecycle.rs"]
mod lifecycle;
#[path = "inspector.rs"]
mod inspector;
#[path = "evidence.rs"]
mod evidence;
#[path = "operations.rs"]
mod operations;

use evidence::Evidence;
use super::{PACK, SIZE, Verification, VerifyResult, find_host, fs, history, skinning_2d};
use crate::{controls_ctx::{find_named_rect, hover_name}, state::GameAspect, timeline_2d_actions as timeline};
use me_ecs::{Entity, LocalTransform};
use me_render::{RenderPipelineAsset, SpriteIk2D, sprite_ik::SpriteIkGeometry2D};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{io::Write, path::Path};
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const PLAIN: ModifiersState = ModifiersState::empty();
const TARGET: &str = "scene_view::ik_target_1";
const ROTATE: &str = "scene_view::ik_rot_1";
const SLOT: &str = "Slot_IkTarget_1";

type Check = fn(&mut Verification, &Evidence) -> VerifyResult;
const CHECKS: &[(&str, &str, [u32; 2], Check)] = &[
    ("IK-UE-01", "add, bind, create, undo and save/reopen", [1600, 900], inspector::create),
    ("IK-UE-01", "upstream gates U1 through U3", [1600, 900], operations::gates),
    ("IK-UE-02", "Flip and undo", [1600, 900], operations::flip),
    ("IK-UE-03", "tip angle, rotation hit and 15-degree snap", [1600, 900], gestures::rotate),
    ("IK-UE-04", "overreach, axis lock and grid snap", [1600, 900], gestures::translate),
    ("IK-UE-05", "target before mesh hit and dead-zone contrast", [1600, 900], gestures::priority),
    ("IK-UE-08", "edit delete, same-frame fallback, Undo/Redo and inactive", [1600, 900], lifecycle::delete),
    ("IK-UE-06", "weight badges, ghost strokes and bypass", [1600, 900], operations::weights),
    ("IK-UE-07", "mirror picker and undo", [1600, 900], operations::mirror),
    ("IK-UE-08", "clone target remap", [1600, 900], |ed, _| lifecycle::clone_target(ed)),
    ("IK-UE-09", "target commit and interrupted drags", [1600, 900], |ed, _| gestures::cancel(ed)),
    ("IK-UE-09", "weight commit and interrupted drags", [1600, 900], |ed, _| gestures::weight(ed)),
    ("IK-UE-09", "Timeline Delete and Play/Pause/Step/Stop", [1600, 900], |ed, _| lifecycle::transport(ed)),
    ("IK-UE-10", "fault repairs and undo", [1600, 900], operations::repair),
    ("IK-UE-11", "Scene overlay and Game Gizmos isolation", [1600, 900], |ed, _| lifecycle::game_isolation(ed)),
    ("IK-UE-12", "200 px geometry at 1600x900", [1600, 900], inspector::narrow),
    ("IK-UE-12", "200 px geometry at 1024x720", [1024, 720], inspector::narrow),
    ("IK-UE-12", "200 px geometry and focused shortcut isolation", [880, 640], inspector::narrow),
    ("IK-UE-13", "pick a tip and create a chain and goal in one edit", [1024, 720], inspector::from_tip),
    ("IK-UE-14", "make a solved goal or match the original to the animated FK pose", [1024, 720], inspector::match_pose),
];

pub(super) fn run(output: &Path, project: &Path) -> VerifyResult {
    let mut report = fs::File::create(output.join("authoring.txt"))?;
    let mut failed = 0;
    let mut editor = Verification::with_dimensions(project, [1600, 900])?;
    for (index, &(id, name, size, check)) in CHECKS.iter().enumerate() {
        // Give each check fresh input, scene and layout state, reusing the headless GPU.
        editor = Verification::with_gpu(project, size, editor.gpu.clone());
        let evidence = Evidence::new(output, id, index, size)?;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut editor, &evidence)));
        let error = match result {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error.to_string()),
            Err(panic) => Some(panic.downcast_ref::<String>().map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked").to_owned()),
        };
        if let Some(error) = error {
            failed += 1;
            writeln!(report, "FAIL {id} {name}: {}", error.replace(['\r', '\n'], " "))?;
        } else {
            writeln!(report, "PASS {id} {name}")?;
        }
    }
    writeln!(report, "{} passed, {failed} failed", CHECKS.len() - failed)?;
    ensure(failed == 0, format!("{failed} Sprite IK authoring checks failed; see {}", output.join("authoring.txt").display()))
}

fn ensure(condition: bool, message: impl Into<String>) -> VerifyResult {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn open(ed: &mut Verification, name: &str) -> Result<Entity, Box<dyn std::error::Error>> {
    let path = ed.state.project_root.join(PACK).join(format!("scenes/{name}.mscene.ron"));
    ed.state.open_scene_document(&path, &mut ed.app)?;
    ed.state.game_aspect = GameAspect::Free;
    ed.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    let host = find_host(ed).ok_or("fixture has no IK host")?;
    skinning_2d::layout(ed, 365.0, false, "timeline");
    enter_2d(ed)?;
    select(ed, host)?;
    Ok(host)
}

fn enter_2d(ed: &mut Verification) -> VerifyResult {
    if !ed.state.scene_is_2d { click(ed, "Scene2DBtn")?; }
    ensure(ed.state.scene_is_2d, "Scene did not enter 2D")
}

fn select(ed: &mut Verification, entity: Entity) -> VerifyResult {
    let id = format!("EntityRow_{}", entity.to_bits());
    if find_named_rect(&ed.tree(), &id).is_none() && let Some(parent) = ed.app.world.get::<me_ecs::ParentEntity>(entity).map(|p| p.0) {
        select(ed, parent)?;
        click(ed, &format!("Fold_Ent_{}", parent.to_bits()))?;
    }
    let tree = ed.tree();
    let r = rect(&tree, &id)?;
    let p = [0.8, 0.65, 0.5].into_iter().map(|f| [r.x + r.width * f, center(r)[1]])
        .find(|p| hover_name(&tree, p[0], p[1]) == id).ok_or_else(|| format!("Hierarchy row has no selection hit: {id}"))?;
    ed.click_position(p);
    ensure(ed.state.selected == Some(entity), "Hierarchy selection did not reach the entity")
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect, Box<dyn std::error::Error>> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing UI node {id}").into())
}

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

fn click(ed: &mut Verification, id: &str) -> VerifyResult {
    let tree = ed.tree();
    let p = center(rect(&tree, id)?);
    let hit = hover_name(&tree, p[0], p[1]);
    ensure(hit == id, format!("center of {id} hit {hit}"))?;
    ed.click_position(p);
    Ok(())
}

fn reveal(ed: &mut Verification, id: &str) -> VerifyResult {
    let tree = ed.tree();
    let field = rect(&tree, id)?;
    let bounds = rect(&tree, "InspectorBody")?;
    if field.y < bounds.y || field.y + field.height > bounds.y + bounds.height {
        ed.move_cursor(center(bounds));
        let delta = (center(bounds)[1] - center(field)[1]) * (40.0 / 66.0);
        ed.controls.handle_wheel(MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, f64::from(delta))),
            Some(&tree), &mut ed.state, &mut ed.app);
    }
    Ok(())
}

fn inspect(ed: &mut Verification, id: &str) -> VerifyResult {
    reveal(ed, id)?;
    click(ed, id)
}

fn expand_ik(ed: &mut Verification) -> VerifyResult {
    if find_named_rect(&ed.tree(), "Slider_IkGlobalWeight").is_none() { inspect(ed, "Fold_SpriteIk2D")?; }
    Ok(())
}

fn label_under(tree: &UiTree, root: &str, text: &str) -> bool {
    tree.iter().any(|(_, node)| {
        let label = match &node.kind {
            WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } | WidgetKind::TextInput { value: text, .. } => text,
            _ => return false,
        };
        if !label.contains(text) { return false; }
        if node.name == root { return true; }
        let mut ancestor = node.parent;
        while let Some(id) = ancestor {
            let Some(parent) = tree.get(id) else { return false; };
            if parent.name == root { return true; }
            ancestor = parent.parent;
        }
        false
    })
}

fn key(ed: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    ed.controls.modifiers = modifiers;
    for pressed in [true, false] {
        ed.controls.route_key(crate::keyboard::EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
            &mut ed.state, &mut ed.app, Some(&mut ed.compositor.scene_renderer));
    }
    ed.controls.modifiers = PLAIN;
}

fn seek(ed: &mut Verification, tick: u32) -> VerifyResult {
    let r = rect(&ed.tree(), "Timeline2dRuler")?;
    let duration = timeline::clip(&ed.state).ok_or("missing Timeline clip")?.duration_ticks;
    ed.click_position([r.x + (r.width * tick as f32 / duration as f32).clamp(1.0, r.width - 1.0), center(r)[1]]);
    ensure(ed.state.anim2d.cursor == tick, format!("Timeline failed to seek Tick {tick}"))
}

fn preview(ed: &mut Verification, tick: u32) -> VerifyResult {
    if ed.state.anim2d.preview.is_none() {
        let previous = ed.state.selected;
        if find_named_rect(&ed.tree(), "Btn_Tl2dTogglePreview").is_none() {
            let owner = ed.entity("Animation");
            select(ed, owner)?;
        }
        click(ed, "Btn_Tl2dTogglePreview")?;
        if let Some(previous) = previous.filter(|&entity| ed.state.selected != Some(entity)) { select(ed, previous)?; }
    }
    seek(ed, tick)?;
    ensure(ed.state.anim2d.preview.is_some_and(|session| session.tick == tick && !session.playing), "missing paused Timeline preview")
}

fn ik(ed: &Verification, host: Entity) -> &SpriteIk2D { ed.app.world.get::<SpriteIk2D>(host).expect("missing SpriteIk2D") }

fn target(ed: &Verification, host: Entity) -> Entity {
    ik(ed, host).solvers[0].target.resolve_target(&ed.app.world).expect("missing live target")
}

fn transform(ed: &Verification, entity: Entity) -> LocalTransform {
    *ed.app.world.get::<LocalTransform>(entity).expect("missing local transform")
}

fn same_transform(a: LocalTransform, b: LocalTransform) -> bool { bytemuck::bytes_of(&a) == bytemuck::bytes_of(&b) }

fn geometry(ed: &mut Verification, host: Entity) -> Result<SpriteIkGeometry2D, Box<dyn std::error::Error>> {
    let settings = ik(ed, host).clone();
    let name = ed.app.world.get::<me_scene::SceneName>(host).ok_or("host has no name")?.0.clone();
    let (scene, _, _) = ed.compositor.prepare_game_capture(&mut ed.app, &mut ed.state, skinning_2d::slot(SIZE)).ok_or("no Game packet")?;
    // Preview extracts from a separate world. Locate its host using the fixture's unique skin binding.
    let mut meshes = scene.sprites.iter().filter_map(|sprite| ed.compositor.scene_renderer.evaluate_sprite_skin(&scene, sprite.entity));
    let mesh = meshes.next().ok_or_else(|| format!("no skinned Game sprite for {name}"))?;
    ensure(meshes.next().is_none(), format!("ambiguous skinned Game sprite for {name}"))?;
    Ok(SpriteIkGeometry2D::sample(&settings, &mesh))
}

fn near(actual: f32, expected: f32) -> bool { (actual - expected).abs() < 1e-3 }

fn angles(ed: &mut Verification, host: Entity, expected: &[f32]) -> VerifyResult {
    let values: Vec<_> = geometry(ed, host)?.joints.iter().map(|joint| joint.rotation_deg).collect();
    ensure(values.len() >= expected.len() && values.iter().zip(expected).all(|(&a, &b)| near(a, b)),
        format!("expected joint angles {expected:?}, got {values:?}"))
}

fn pixels(ed: &mut Verification, expected: &[([u32; 2], [u8; 3])]) -> VerifyResult {
    let image = skinning_2d::game(ed, SIZE)?;
    for &([x, y], rgb) in expected {
        let observed = &image.get_pixel(x, y).0[..3];
        ensure(observed == rgb, format!("Game pixel ({x}, {y}) expected {rgb:?}, got {observed:?}"))?;
    }
    Ok(())
}
