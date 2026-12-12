//! Sorting Group acceptance through the Editor's regular input, scene and Game paths.

use super::{Verification, auto_layout::{key, redo, undo}, copy_fixture, find_named_rect};
use image::RgbaImage;
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_gpu::OffscreenCaptureTarget;
use me_render::{Frame2dStats, RenderPipelineAsset};
use me_scene::{RectTransform, SceneAsset, SceneName, TransactionLog};
use me_ui::{UiStyle, UiTree, WidgetKind};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

#[path = "headless_sorting_group_evidence/runtime.rs"]
mod runtime;
use runtime::{canvas_click, cross_page, cross_page_fixture, fixture_guid, interleave, legacy, narrow, probe_debug,
    readonly_regression, stream, wt05_kinds, wt05_sliced};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type Samples = &'static [(f32, f32, [u8; 4])];
const PACK: &str = "assets/sprite-sorting-group";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/sprite-sorting-group";
const S1: &str = "S1_CrossLayer";
const S2A: &str = "S2_NestedLocal";
const S2B: &str = "S2_NestedRootEscape";
const S3A: &str = "S3_InterleaveSprites";
const S3B: &str = "S3_WorldStreamTilemap";
const S4: &str = "S4_DisabledGroup";
const S5: &str = "S5_ReparentTieBreak";
const S6: &str = "S6_PlayStop";
const SIZES: [[u32; 2]; 2] = [[1280, 720], [1024, 768]];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const CROSS: Samples = &[(-2.5, 0., BLACK), (-1.5, 0., BLUE), (-1., 0., RED), (-0.5, 0., GREEN), (0., 0., YELLOW), (0.5, 0., YELLOW), (1.5, 0., YELLOW)];
const DISABLED: Samples = &[(-1.5, 0., BLUE), (-1., 0., BLUE), (0., 0., GREEN), (0.5, 0., GREEN), (1.5, 0., YELLOW)];
const LOCAL: Samples = &[(-1., 0., RED), (-0.5, 0., YELLOW), (0., 0., GREEN), (0.5, 0.75, WHITE)];
const ESCAPE: Samples = &[(0., 0., YELLOW), (0.5, 0.75, YELLOW)];
const INTERLEAVE: Samples = &[(-1.375, 0., BLUE), (-1.125, 0., CYAN), (-0.875, 0., RED), (-0.625, 0., GREEN), (0., 0., YELLOW)];
const STREAM: Samples = &[(-1.25, 0.25, CYAN), (-0.75, 0.25, WHITE), (0., 0.25, RED)];
const TIE_0: Samples = &[(0., 0., CYAN), (0., 1.5, YELLOW)];
const TIE_1: Samples = &[(0., 0., GREEN), (0., 1.5, YELLOW)];
const TIE_2: Samples = &[(0., 0., RED), (0., 1.5, BLUE)];
const PLAY: Samples = &[(-1., 0., RED), (0., 0., GREEN)];
const REGRESSIONS: &[(&str, &str)] = &[
    ("reg-atlas-main", "assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron"),
    ("reg-atlas-pages", "assets/sprite-atlas-pixel-perfect/scenes/AtlasPages.mscene.ron"),
    ("reg-tilemap", "assets/tilemap-grid/scenes/Main.mscene.ron"),
    ("reg-canvas", "assets/canvas-2d-mvp/scenes/Main.mscene.ron"),
    ("reg-platformer", "assets/canvas-platformer-sample/scenes/Main.mscene.ron"),
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-sprite-sorting-group")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
        let dir = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("expected --verify-sprite-sorting-group <output directory>")?;
        let dir = PathBuf::from(dir);
        let fallback = args.iter().any(|arg| arg == "--sorting-group-missing-page");
        std::thread::Builder::new().name("sorting-group-acceptance".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&dir, fallback).map_err(|err| err.to_string()))?.join().map_err(|_| "sorting group verification thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, detail: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(detail.into().into()) }
}

fn scene(name: &str) -> String { format!("{PACK}/scenes/{name}.mscene.ron") }

fn open(editor: &mut Verification, path: &str) -> Result {
    let path = editor.state.project_root.join(path);
    editor.state.try_load_mscene_path_into_viewport(&path, &mut editor.app, Some(&mut editor.compositor.scene_renderer))?;
    editor.app.tick_edit_only();
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    require(editor.state.active_scene_path.as_deref() == Some(&path), format!("open did not select {}", path.display()))
}

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.click(&format!("EntityRow_{}::lbl", entity.to_bits()));
    assert_eq!(editor.state.selected, Some(entity), "Hierarchy selection for {name}");
    entity
}

fn center(editor: &mut Verification, id: &str) -> [f32; 2] {
    let rect = find_named_rect(&editor.tree(), id).unwrap_or_else(|| panic!("missing {id}"));
    [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0]
}

fn drag(editor: &mut Verification, source: &str, target: &str) {
    let source = editor.entity(source);
    let source = center(editor, &format!("EntityRow_{}::lbl", source.to_bits()));
    let target = if target == "HierSceneRoot" { target.to_owned() } else { format!("EntityRow_{}", editor.entity(target).to_bits()) };
    let target = center(editor, &target);
    editor.pointer(source, ElementState::Pressed);
    editor.move_cursor([source[0] + 12.0, source[1]]);
    editor.move_cursor(target);
    editor.pointer(target, ElementState::Released);
}

fn history(editor: &Verification) -> [usize; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}

#[derive(Deserialize)]
struct SceneGroups { entities: Vec<GroupEntity> }
#[derive(Deserialize)]
struct GroupEntity { name: String, #[serde(default)] sorting_group: Option<Group> }
#[derive(Deserialize, Debug, PartialEq, Eq)]
struct Group { enabled: bool, sorting_layer: String, order_in_layer: i32, sort_at_root: bool }

fn groups(doc: &SceneAsset) -> Result<SceneGroups> {
    // Read the persisted component through the normal scene document boundary.
    Ok(ron::from_str(&ron::to_string(doc)?)?)
}

fn group(editor: &mut Verification, name: &str) -> Result<Option<Group>> {
    let doc = me_scene::capture_scene_document(&mut editor.app.world, "Sorting Group acceptance");
    Ok(groups(&doc)?.entities.into_iter().find(|entity| entity.name == name).ok_or_else(|| format!("missing {name}"))?.sorting_group)
}

#[derive(Serialize)]
struct Draws {
    world_quads: usize,
    world_batches: usize,
    tile_quads: usize,
    tile_batches: usize,
    uploaded_chunks: usize,
}
impl From<Frame2dStats> for Draws {
    fn from(frame: Frame2dStats) -> Self {
        Self { world_quads: frame.world.quads, world_batches: frame.world.batches, tile_quads: frame.tilemap.quads,
            tile_batches: frame.tilemap.batches, uploaded_chunks: frame.tilemap.uploaded_chunks }
    }
}

fn game_tree([w, h]: [u32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(w as f32), height: Some(h as f32), ..Default::default() });
    tree.set_root(game);
    tree.compute_layout(w as f32, h as f32);
    tree
}

fn frame(editor: &mut Verification, size: [u32; 2], path: &Path) -> Result<(RgbaImage, Frame2dStats)> {
    let tree = game_tree(size);
    let target = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let image = editor.capture_tree(&tree, Some((&target, size)), path)?;
    let stats = editor.app.world.resource::<crate::compositor::GameFrameStats>().0.ok_or("Game frame stats unavailable")?;
    Ok((image, stats))
}

fn capture(editor: &mut Verification, output: &Path, label: &str, samples: Samples, expected: Option<[usize; 4]>) -> Result {
    let mut failure = None;
    for [w, h] in SIZES {
        let stem = output.join(format!("{label}-{w}x{h}"));
        let (image, stats) = frame(editor, [w, h], &stem.with_extension("png"))?;
        let draws = [stats.world.quads, stats.world.batches, stats.tilemap.quads, stats.tilemap.batches];
        let mut points = Vec::new();
        for &(x, y, expected) in samples {
            let scale = h as f32 / 6.0;
            let p = [(w as f32 / 2.0 + scale * x) as u32, (h as f32 / 2.0 - scale * y) as u32];
            let actual = image.get_pixel(p[0], p[1]).0;
            if actual != expected && failure.is_none() { failure = Some(format!("{label} {w}x{h} at {p:?}: {actual:?} expected {expected:?}")); }
            points.push(json!({"point": p, "actual": actual, "expected": expected}));
        }
        fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(&json!({ "draws": Draws::from(stats), "samples": points,
            "light_layers": stats.lighting.matched_layers, "active_lights": stats.lighting.active_lights }))?)?;
        if let Some(expected) = expected && draws != expected && failure.is_none() { failure = Some(format!("{label} {w}x{h}: draws {draws:?}, expected {expected:?}")); }
    }
    failure.map_or(Ok(()), |detail| Err(detail.into()))
}

fn same_images(output: &Path, left: &str, right: &str) -> Result {
    for [w, h] in SIZES {
        let image = |name| image::open(output.join(format!("{name}-{w}x{h}.png"))).map(|png| png.into_rgba8());
        require(image(left)? == image(right)?, format!("{left} and {right} differ at {w}x{h}"))?;
    }
    Ok(())
}

fn remove_group(editor: &mut Verification) -> Result {
    editor.click("CompMenu_SortingGroup");
    editor.click("CompCtx_Remove");
    Ok(())
}

fn wt01(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S1))?;
    capture(editor, out, S1, CROSS, Some([4, 1, 0, 0]))?;
    probe_debug(editor, out, S1, &[("BgProp", 3, 1), ("Cloak", 1, 1), ("Armor", 2, 1), ("FgObstruction", 4, 1)], Some(&[0]))?;
    select(editor, "HeroGroup");
    let count = history(editor)[0];
    remove_group(editor)?;
    require(group(editor, "HeroGroup")?.is_none() && history(editor)[0] == count + 1, "remove did not commit one transaction")?;
    for name in ["Cloak", "Armor"] {
        let child = editor.entity(name);
        require(editor.app.world.get::<ParentEntity>(child).map(|p| p.0) == editor.state.selected, "remove detached a child")?;
    }
    capture(editor, out, "S1-removed", DISABLED, Some([4, 1, 0, 0]))?;
    undo(editor);
    capture(editor, out, "S1-remove-undo", CROSS, Some([4, 1, 0, 0]))?;
    redo(editor);
    capture(editor, out, "S1-remove-redo", DISABLED, Some([4, 1, 0, 0]))?;
    undo(editor);
    select(editor, "HeroGroup");
    key(editor, KeyCode::Delete, ModifiersState::empty());
    require(history(editor)[0] == count + 1, "delete subtree did not commit one transaction")?;
    capture(editor, out, "S1-deleted", &[(-1., 0., BLUE), (0., 0., YELLOW)], Some([2, 1, 0, 0]))?;
    undo(editor);
    capture(editor, out, "S1-delete-undo", CROSS, Some([4, 1, 0, 0]))?;
    same_images(out, S1, "S1-delete-undo")
}

fn wt01_mount(editor: &mut Verification) -> Result {
    open(editor, &scene(S1))?;
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    let count = history(editor)[0];
    editor.click("CreateSortingGroupBtn");
    let entity = editor.state.selected.ok_or("creation did not select the Sorting Group")?;
    let name = editor.app.world.get::<SceneName>(entity).ok_or("created container lacks a name")?.0.clone();
    require(group(editor, &name)? == Some(Group { enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false })
        && editor.app.world.get::<RectTransform>(entity).is_none() && !editor.state.rect_tool && history(editor)[0] == count + 1,
        "creation did not produce the default non-Canvas component and one transaction")?;
    undo(editor);
    let sprite = select(editor, "BgProp");
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-render-2d");
    editor.click("Add2D_SortingGroup");
    require(group(editor, "BgProp")?.is_some() && editor.app.world.get::<RectTransform>(sprite).is_none() && history(editor)[0] == count + 1,
        "Component menu did not mount one Sorting Group on the Sprite")?;
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-render-2d");
    require(editor.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Already added")),
        "duplicate Sorting Group menu item lacks its disabled-state label")?;
    crate::control_actions::handle_unity_command("Add2D_SortingGroup", &mut editor.state, &mut editor.app, None);
    require(history(editor)[0] == count + 1, "duplicate backend command changed undo history")?;
    key(editor, KeyCode::Escape, ModifiersState::empty());
    undo(editor);
    require(group(editor, "BgProp")?.is_none(), "mount Undo did not remove the component")?;
    select(editor, "MainCamera2D");
    editor.click("OpenAddCompBtn");
    require(find_named_rect(&editor.tree(), "AddCompSearchInput").is_some(), "Add Component search missing")?;
    for letter in ["s", "o", "r", "t"] {
        editor.controls.route_key(crate::keyboard::EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(letter) },
            &mut editor.state, &mut editor.app, None);
    }
    key(editor, KeyCode::Enter, ModifiersState::empty());
    let camera = editor.entity("MainCamera2D");
    require(group(editor, "MainCamera2D")?.is_some() && editor.app.world.get::<RectTransform>(camera).is_none() && history(editor)[0] == count + 1,
        "Add Component search did not mount Sorting Group in one transaction")?;
    undo(editor);
    require(group(editor, "MainCamera2D")?.is_none(), "search attach Undo left Sorting Group on the camera")
}

fn wt02(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S2A))?;
    capture(editor, out, S2A, LOCAL, Some([5, 1, 0, 0]))?;
    probe_debug(editor, out, S2A, &[("Body", 3, 1), ("Hilt", 1, 1), ("Gem", 4, 1), ("FrontHand", 2, 1), ("ExtSiblingGuard", 6, 1)], Some(&[0]))?;
    let gem = select(editor, "Gem");
    require(find_named_rect(&editor.tree(), "SgRendererScopeBanner").is_some(), "nested renderer scope banner missing")?;
    let before = editor.app.world.get::<WorldTransform>(gem).ok_or("Gem world transform")?.translation();
    let weapon = select(editor, "WeaponGroup");
    require(find_named_rect(&editor.tree(), "SortingGroupEffectiveCard").is_some(), "nested group effective card missing")?;
    editor.click("Chk_SortingGroupSortAtRoot");
    let tree = editor.tree();
    require(find_named_rect(&tree, &format!("EntityRow_{}::rail_escape_anchor", weapon.to_bits())).is_some(),
        "Hierarchy escape anchor did not appear on the nested group")?;
    require(group(editor, "WeaponGroup")?.is_some_and(|group| group.sort_at_root), "Sort At Root did not change")?;
    require(editor.app.world.get::<WorldTransform>(gem).unwrap().translation() == before, "escaping changed the child position")?;
    capture(editor, out, "S2-live-escape", ESCAPE, Some([5, 1, 0, 0]))?;
    probe_debug(editor, out, "S2-live-escape", &[("Body", 3, 1), ("FrontHand", 2, 1), ("ExtSiblingGuard", 6, 1), ("Hilt", 1, 1), ("Gem", 4, 1)], Some(&[0]))?;
    open(editor, &scene(S2B))?;
    capture(editor, out, S2B, ESCAPE, Some([5, 1, 0, 0]))?;
    same_images(out, S2B, "S2-live-escape")
}

fn wt03(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S5))?;
    capture(editor, out, S5, TIE_0, Some([5, 1, 0, 0]))?;
    probe_debug(editor, out, S5, &[("TwinA", 1, 1), ("TwinB", 2, 1), ("MidBlue", 3, 1), ("MidYellow", 4, 1), ("LooseRaw", 0, 1)], Some(&[0]))?;
    let loose = editor.entity("LooseRaw");
    let hero = editor.entity("HeroGroup");
    let count = history(editor)[0];
    drag(editor, "LooseRaw", "HeroGroup");
    require(editor.app.world.get::<ParentEntity>(loose).is_some_and(|p| p.0 == hero)
        && editor.app.world.get::<LocalTransform>(loose).unwrap().translation == [-1.0, 0.0, 0.0]
        && editor.app.world.get::<WorldTransform>(loose).unwrap().translation().length() <= 1e-6
        && history(editor)[0] == count + 1, "reparent did not preserve pose in one transaction")?;
    capture(editor, out, "S5-reparent", TIE_1, Some([5, 1, 0, 0]))?;
    undo(editor);
    require(editor.app.world.get::<ParentEntity>(loose).is_none(), "Undo did not detach LooseRaw")?;
    redo(editor);
    require(editor.app.world.get::<ParentEntity>(loose).is_some_and(|p| p.0 == hero), "Redo did not reattach LooseRaw")?;
    drag(editor, "LooseRaw", "HierSceneRoot");
    require(editor.app.world.get::<ParentEntity>(loose).is_none()
        && editor.app.world.get::<WorldTransform>(loose).unwrap().translation().length() <= 1e-6, "detach changed the position or parent")?;
    let twin = editor.entity("TwinA");
    let twin_pos = editor.app.world.get::<WorldTransform>(twin).unwrap().translation();
    drag(editor, "TwinA", "MidA");
    let mid = editor.entity("MidA");
    require(editor.app.world.get::<ParentEntity>(twin).is_some_and(|p| p.0 == mid)
        && (editor.app.world.get::<WorldTransform>(twin).unwrap().translation() - twin_pos).length() <= 1e-6, "cross-group reparent lost parent or position")?;
    undo(editor);
    let before = (history(editor), editor.state.scene_dirty);
    drag(editor, "HeroGroup", "TwinA");
    require((history(editor), editor.state.scene_dirty) == before
        && editor.app.world.get::<ParentEntity>(hero).is_none(), "cycle attempt changed parent, history or dirty flag")
}

fn wt04(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S1))?;
    select(editor, "HeroGroup");
    let count = history(editor)[0];
    editor.click("Chk_SortingGroupEnabled");
    require(history(editor)[0] == count + 1 && group(editor, "HeroGroup")?.is_some_and(|g| !g.enabled), "disable did not commit one transaction")?;
    capture(editor, out, "S4-live", DISABLED, Some([4, 1, 0, 0]))?;
    probe_debug(editor, out, "S4-live", &[("Cloak", 1, 1), ("BgProp", 3, 1), ("FgObstruction", 4, 1), ("Armor", 2, 1)], Some(&[0]))?;
    select(editor, "Cloak");
    require(editor.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. }
        if node.name.starts_with("SgRendererScopeBanner") && text.contains("Disabled"))), "disabled group scope banner missing")?;
    for (action, label, truth) in [(undo as fn(&mut Verification), "S4-undo", CROSS), (redo, "S4-redo", DISABLED), (undo, "S4-undo-again", CROSS)] {
        action(editor);
        capture(editor, out, label, truth, Some([4, 1, 0, 0]))?;
    }
    let hero = select(editor, "HeroGroup");
    editor.click("InspActiveToggle");
    require(editor.app.world.get::<me_scene::SceneActive>(hero).is_some_and(|active| !active.0), "entity active toggle did not deactivate HeroGroup")?;
    capture(editor, out, "S4-inactive", &[(-1., 0., BLUE), (0., 0., YELLOW)], Some([2, 1, 0, 0]))?;
    open(editor, &scene(S4))?;
    capture(editor, out, S4, DISABLED, Some([4, 1, 0, 0]))?;
    same_images(out, S4, "S4-live")?;
    open(editor, &scene(S2B))?;
    select(editor, "WeaponGroup");
    editor.click("Chk_SortingGroupEnabled");
    require(group(editor, "WeaponGroup")?.is_some_and(|g| !g.enabled && g.sort_at_root), "disable changed the persisted root flag")?;
    capture(editor, out, "S2-escape-disabled", &[(0., 0., YELLOW), (0.5, 0.75, WHITE)], Some([5, 1, 0, 0]))
}

fn wt05(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S5))?;
    let path = editor.state.project_root.join(scene(S5));
    let meta = fs::read(me_asset::AssetMeta::sidecar_path(&path))?;
    drag(editor, "LooseRaw", "HeroGroup");
    for name in ["TwinB", "MidB"] {
        let entity = select(editor, name);
        let tree = editor.tree();
        require(find_named_rect(&tree, &format!("EntityRow_{}::tie_rank", entity.to_bits())).is_some(),
            format!("{name} selection did not expose the hierarchy tie rank"))?;
        let before = (*editor.app.world.get::<LocalTransform>(entity).unwrap(), editor.app.world.get::<ParentEntity>(entity).map(|p| p.0));
        let count = history(editor)[0];
        key(editor, KeyCode::ArrowUp, ModifiersState::ALT);
        let after = (*editor.app.world.get::<LocalTransform>(entity).unwrap(), editor.app.world.get::<ParentEntity>(entity).map(|p| p.0));
        require(before == after && history(editor)[0] == count + 1, format!("{name} reorder changed pose/parent or failed to commit"))?;
    }
    capture(editor, out, "S5-reordered", TIE_2, Some([5, 1, 0, 0]))?;
    for (action, label, truth) in [
        (undo as fn(&mut Verification), "S5-undo-mid", &[(0., 0., RED), (0., 1.5, YELLOW)][..]),
        (undo, "S5-undo-twin", TIE_1), (undo, "S5-undo-reparent", TIE_0),
        (redo, "S5-redo-reparent", TIE_1), (redo, "S5-redo-twin", &[(0., 0., RED), (0., 1.5, YELLOW)][..]), (redo, "S5-redo-mid", TIE_2),
    ] {
        action(editor);
        capture(editor, out, label, truth, Some([5, 1, 0, 0]))?;
    }
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    require(!editor.state.scene_dirty && fs::read(me_asset::AssetMeta::sidecar_path(&path))? == meta, "save did not clear dirty or changed the sidecar")?;
    open(editor, &scene(S5))?;
    capture(editor, out, "S5-reopened", TIE_2, Some([5, 1, 0, 0]))?;
    probe_debug(editor, out, "S5-reopened", &[("LooseRaw", 0, 1), ("TwinB", 2, 1), ("TwinA", 1, 1), ("MidYellow", 4, 1), ("MidBlue", 3, 1)], Some(&[0]))?;
    same_images(out, "S5-reordered", "S5-reopened")
}

fn set_order(editor: &mut Verification, value: i32) {
    editor.click("CanvasEdit_SortingGroupOrder");
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(&value.to_string(), &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn wt06_play(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S6))?;
    capture(editor, out, "S6-f0", CROSS, Some([4, 1, 0, 0]))?;
    probe_debug(editor, out, "S6-f0", &[("BgProp", 3, 1), ("Cloak", 1, 1), ("Armor", 2, 1), ("FgObstruction", 4, 1)], Some(&[0]))?;
    editor.click("PlayButton");
    editor.click("PauseButton");
    editor.click("StepButton");
    let hero = editor.entity("HeroGroup");
    let group_value = group(editor, "HeroGroup")?.ok_or("first Play frame lacks group")?;
    let host = editor.app.world.get_non_send::<me_script::ScriptHost>().ok_or("Play script host missing")?;
    let fault = host.slot_status(hero, 1).and_then(|slot| slot.fault.as_ref());
    require(group_value.enabled && group_value.order_in_layer == 5 && fault.is_some_and(|fault| fault.message.contains("SortingGroupFaultRollback"))
        && host.slot_status(hero, 2).is_some_and(|slot| slot.fault.is_none()), "first fixed frame failed slot rollback/healthy update")?;
    capture(editor, out, "S6-f1", PLAY, Some([4, 1, 0, 0]))?;
    probe_debug(editor, out, "S6-f1", &[("BgProp", 3, 1), ("FgObstruction", 4, 1), ("Cloak", 1, 1), ("Armor", 2, 1)], Some(&[0]))?;
    editor.click("PlayButton");
    require(!editor.state.scene_dirty, "clean Stop marked scene dirty")?;
    capture(editor, out, "S6-stopped", CROSS, Some([4, 1, 0, 0]))?;
    same_images(out, "S6-f0", "S6-stopped")?;
    select(editor, "HeroGroup");
    set_order(editor, 3);
    require(editor.state.scene_dirty && group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer == 3), "edit did not set order 3 and dirty flag")?;
    editor.click("PlayButton");
    editor.click("PlayButton");
    require(editor.state.scene_dirty, "Stop lost existing dirty flag")?;
    undo(editor);
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer == 0), "Undo after Stop did not restore the rebound group")
}

fn wt06_scrub(editor: &mut Verification) -> Result {
    open(editor, &scene(S1))?;
    select(editor, "HeroGroup");
    let before = history(editor);
    let [x, y] = center(editor, "SortingGroupOrderScrub");
    editor.pointer([x, y], ElementState::Pressed);
    for dx in [8.0, 20.0, 32.0, 48.0, 64.0] { editor.move_cursor([x + dx, y]); }
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer != 0), "scrub did not preview before release")?;
    editor.pointer([x + 64.0, y], ElementState::Released);
    require(history(editor)[0] == before[0] + 1, "scrub did not merge into one transaction")?;
    undo(editor);
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer == 0), "single Undo failed to restore scrub baseline")?;
    let before = (history(editor), editor.state.scene_dirty);
    editor.pointer([x, y], ElementState::Pressed);
    editor.move_cursor([x + 48.0, y]);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    editor.pointer([x + 48.0, y], ElementState::Released);
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer == 0) && (history(editor), editor.state.scene_dirty) == before,
        "Esc scrub cancellation changed the document or history")?;
    editor.pointer([x, y], ElementState::Pressed);
    editor.move_cursor([x + 48.0, y]);
    key(editor, KeyCode::KeyP, ModifiersState::CONTROL);
    require(editor.state.is_playing && group(editor, "HeroGroup")?.is_some_and(|g| g.order_in_layer == 0), "Play carried a pending scrub into runtime")?;
    key(editor, KeyCode::KeyP, ModifiersState::CONTROL);
    editor.pointer([x + 48.0, y], ElementState::Released);
    require(!editor.state.is_playing && (history(editor), editor.state.scene_dirty) == before, "Play cancelled scrub changed the edit history")
}

fn wt06_layers(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene("WT06_Lighting"))?;
    select(editor, "HeroGroup");
    let (lit, before) = frame(editor, SIZES[0], &out.join("WT06-lit.png"))?;
    editor.click("SortingGroupLayerPickBtn");
    let tree = editor.tree();
    let foreground = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if text == "Foreground" => node.parent.and_then(|id| tree.get(id)).map(|node| node.name.clone()),
        _ => None,
    }).ok_or("Foreground item is missing")?;
    editor.click(&foreground);
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.sorting_layer == "Foreground"), "layer picker did not change the group")?;
    let (unlit, after) = frame(editor, SIZES[0], &out.join("WT06-unlit.png"))?;
    let point = [520, 360];
    require(before.lighting.targets_layer("Gameplay") && !after.lighting.targets_layer("Foreground")
        && before.world.batches == 1 && after.world.batches == 1
        && unlit.get_pixel(point[0], point[1])[0] < lit.get_pixel(point[0], point[1])[0],
        "effective root layer did not update lighting and keep one batch")?;
    undo(editor);
    let (restored, _) = frame(editor, SIZES[0], &out.join("WT06-light-undo.png"))?;
    require(lit == restored, "layer Undo did not restore the lit image")?;

    open(editor, &scene("WT06_UnknownLayer"))?;
    select(editor, "HeroGroup");
    require(!editor.state.scene_dirty && find_named_rect(&editor.tree(), "SortingGroupUnknownLayerCard").is_some(), "unknown layer opening mutated the scene or lacks the warning")?;
    let count = history(editor)[0];
    editor.click("Btn_SortingGroupResetLayerDefault");
    require(history(editor)[0] == count + 1 && group(editor, "HeroGroup")?.is_some_and(|g| g.sorting_layer == "Default"), "unknown layer repair did not commit Default")?;
    undo(editor);
    require(group(editor, "HeroGroup")?.is_some_and(|g| g.sorting_layer == "UnknownFoo"), "Undo did not restore unknown layer text")
}

#[derive(Serialize)]
struct Check { id: String, status: &'static str, detail: String }

fn record(checks: &mut Vec<Check>, id: &str, run: impl FnOnce() -> Result) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    let (status, detail) = match result {
        Ok(Ok(())) => ("PASS", String::new()),
        Ok(Err(err)) => ("FAIL", err.to_string()),
        Err(payload) => ("FAIL", payload.downcast_ref::<String>().cloned().or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_else(|| "verification panicked".into())),
    };
    println!("{id} {status} {detail}");
    checks.push(Check { id: id.into(), status, detail });
}

fn verify(dir: &Path, fallback: bool) -> Result {
    let root = std::env::current_dir()?.canonicalize()?;
    let evidence = root.join(EVIDENCE);
    fs::create_dir_all(&evidence)?;
    let evidence = evidence.canonicalize()?;
    let output = std::path::absolute(dir)?;
    require(!output.components().any(|component| matches!(component, std::path::Component::ParentDir)), "output cannot contain parent traversal")?;
    // Resolve the parent before creating the run so a junction cannot redirect output.
    let parent = output.parent().ok_or("expected a run directory below the evidence root")?;
    let parent = parent.canonicalize()?;
    require(parent.starts_with(&evidence), format!("output must be below {EVIDENCE}"))?;
    let output = parent.join(output.file_name().ok_or("empty output directory name")?);
    fs::create_dir(&output)?;
    let project = output.join("project");
    copy_fixture(&root.join(PACK), &project.join(PACK))?;
    if !fallback {
        cross_page_fixture(&project)?;
        for (label, relative) in REGRESSIONS {
            if *label == "reg-atlas-pages" { continue; }
            let pack = Path::new(relative).parent().unwrap().parent().unwrap();
            if root.join(pack).is_dir() { copy_fixture(&root.join(pack), &project.join(pack))?; }
        }
    }
    me_asset::bake_sprite_atlases(&project, false)?;
    if fallback {
        let index = me_asset::SpriteAssetIndex::scan(&project)?;
        let catalog = me_asset::SpriteAtlasCatalog::open(&project, &index)?;
        let manifest = catalog.manifest(fixture_guid(3)).ok_or("GroupAtlas manifest unavailable")?;
        require(manifest.pages.len() == 1, "GroupAtlas must pack onto one page")?;
        fs::remove_file(catalog.page_path(manifest, 0).ok_or("GroupAtlas page 0 placement unavailable")?)?;
    }
    let mut editor = Verification::new(&project)?;
    let adapter = editor.gpu.adapter.get_info();
    editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: editor.gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    let mut checks = Vec::new();
    if fallback {
        record(&mut checks, "WT-06C-missing-page", || interleave(&mut editor, &output, true));
    } else {
        record(&mut checks, "WT-01A/B", || wt01_mount(&mut editor));
        record(&mut checks, "WT-01C/D", || wt01(&mut editor, &output));
        record(&mut checks, "WT-02A/B", || wt02(&mut editor, &output));
        record(&mut checks, "WT-03A/B", || wt03(&mut editor, &output));
        record(&mut checks, "WT-04A/B", || wt04(&mut editor, &output));
        record(&mut checks, "WT-05A", || {
            let save_project = output.join("saved-project");
            copy_fixture(&root.join(PACK), &save_project.join(PACK))?;
            me_asset::bake_sprite_atlases(&save_project, false)?;
            let mut save_editor = Verification::with_gpu(&save_project, super::DIMENSIONS, editor.gpu.clone());
            wt05(&mut save_editor, &output)
        });
        record(&mut checks, "WT-05B-sliced", || wt05_sliced(&mut editor, &output));
        record(&mut checks, "WT-05B-kinds", || wt05_kinds(&mut editor, &output));
        record(&mut checks, "WT-06A", || wt06_layers(&mut editor, &output));
        record(&mut checks, "WT-06B", || wt06_scrub(&mut editor));
        record(&mut checks, "WT-06C-atlas", || {
            let mut fresh = Verification::with_gpu(&project, super::DIMENSIONS, editor.gpu.clone());
            interleave(&mut fresh, &output, false)
        });
        record(&mut checks, "WT-06C-stream", || stream(&mut editor, &output));
        record(&mut checks, "WT-06C-cross-page", || {
            let mut fresh = Verification::with_gpu(&project, super::DIMENSIONS, editor.gpu.clone());
            cross_page(&mut fresh, &output)
        });
        record(&mut checks, "WT-06D", || wt06_play(&mut editor, &output));
        record(&mut checks, "WT-07-archives", || legacy(&root, &output));
        record(&mut checks, "WT-07-editor-canvas-click", || canvas_click(&mut editor, &output));
        record(&mut checks, "WT-07-V18-render", || readonly_regression(&mut editor, &output, "reg-v18", &format!("{PACK}/legacy/OriginalWriterV18.mscene.ron")));
        for &(label, relative) in REGRESSIONS {
            if label == "reg-platformer" && !project.join(relative).is_file() {
                checks.push(Check { id: format!("WT-07-{label}"), status: "NOT_RUN", detail: "PendingUpstreamAsset".into() });
            } else {
                record(&mut checks, &format!("WT-07-{label}"), || readonly_regression(&mut editor, &output, label, relative));
            }
        }
        record(&mut checks, "WT-07-narrow", || narrow(&mut editor, &output));
    }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({
        "build_id": me_project::BUILD_ID, "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend) }, "checks": checks,
    }))?)?;
    require(checks.iter().all(|check| check.status != "FAIL"), "see Sorting Group summary.json")
}
