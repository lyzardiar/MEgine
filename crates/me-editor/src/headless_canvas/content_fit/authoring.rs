//! Content-size authoring, transaction and persistence checks using the Editor host.

use super::*;
use crate::controls_ctx::find_named_rect;
use crate::headless_canvas::auto_layout::input;
use crate::state::OpenMenu;
use crate::theme_ext::pk;
use me_ecs::LocalTransform;
use me_render::{Camera3D, CameraProjection};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn, CanvasSpawnParent};
use me_scene::{CanvasBindingSlot, CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode::PreferredSize, ContentFitMode::Unconstrained, ContentSizeFitter, LayoutGroupKind, LayoutPadding, SceneOp, TransactionBatch, UiCanvas, UiLayoutElement, UiLayoutGroup, load_scene_ron};
use me_ui_bridge::{CanvasLayoutAxisSource as Source, ContentFitIssueKind as Issue};

const DEFAULT_FIT: ContentSizeFitter = ContentSizeFitter { enabled: true, horizontal_fit: Unconstrained, vertical_fit: PreferredSize };
const MENU: &str = "CompMenu_ContentSizeFitter";

pub(super) fn authored(editor: &mut Verification, name: &str) -> RectTransform {
    let entity = editor.entity(name);
    *editor.app.world.get(entity).unwrap()
}

fn menu(editor: &mut Verification, ids: &[&str]) {
    for id in ids { click(editor, id); }
}

fn add_menu(editor: &mut Verification) { menu(editor, &["OpenAddCompBtn", "MenuSub_comp-layout"]); }

fn choose_entity(editor: &mut Verification, entity: Entity) { editor.state.select_entity(Some(entity), &editor.app); }

fn count_nodes(tree: &UiTree, id: &str) -> usize { tree.iter().filter(|(_, node)| node.name == id).count() }

pub(super) fn setup(editor: &mut Verification, _: &Path) -> VerifyResult {
    menu(editor, &["Menu_GameObject", "MenuSub_go-ui", "Menu_CreateUiScrollView"]);
    let scroll = editor.state.selected.expect("new Scroll View");
    let content = CanvasBindingSlot::ScrollContent.resolve(&editor.app.world, scroll).expect("new Scroll View content");
    let original = *editor.app.world.get::<RectTransform>(content).unwrap();
    let transactions = history(editor).undo_len();
    click(editor, "Btn_ScrollSetupAutoContent");
    let configured = *editor.app.world.get::<RectTransform>(content).unwrap();
    assert_eq!((configured.anchor_min, configured.anchor_max, configured.pivot, configured.size_delta[0]), ([0., 1.], [1., 1.], [0.5, 1.], 0.));
    let group = *editor.app.world.get::<UiLayoutGroup>(content).unwrap();
    let LayoutGroupKind::Vertical(linear) = group.kind else { panic!("Scroll setup must create a Vertical Layout Group"); };
    assert_eq!(group.padding, LayoutPadding { left: 10., right: 10., top: 10., bottom: 10. });
    assert_eq!(linear.spacing, 10.);
    assert!(linear.child_control_width && linear.child_control_height && linear.child_force_expand_width && !linear.child_force_expand_height);
    assert_eq!(editor.app.world.get(content), Some(&DEFAULT_FIT));
    assert_eq!(history(editor).undo_len(), transactions + 1);

    choose_entity(editor, content);
    add_menu(editor);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, "Add2D_ContentSizeFitter").is_none(), "duplicate command must be unavailable");
    let disabled = tree.iter().find_map(|(_, n)| {
        let WidgetKind::Label { text, .. } = &n.kind else { return None; };
        if text != "Content Size Fitter" { return None; }
        tree.get(n.parent?).filter(|row| row.name.contains("_Disabled_"))
    }).expect("disabled Content Size Fitter menu row");
    assert!(disabled.children.iter().filter_map(|&child| tree.get(child)).any(|n| matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Already added")));
    editor.click_position(center(disabled.computed_rect));
    assert_eq!(history(editor).undo_len(), transactions + 1);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::AddComponent, "Escape closes the Layout submenu first");
    assert!(editor.state.submenu_id.is_none());
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::None, "Close Add Component before invoking scene Undo");
    undo(editor);
    assert_eq!(editor.app.world.get(content), Some(&original));
    assert!(editor.app.world.get::<ContentSizeFitter>(content).is_none() && editor.app.world.get::<UiLayoutGroup>(content).is_none());
    assert_eq!(history(editor).undo_len(), transactions);
    redo(editor);
    assert_eq!(editor.app.world.get(content), Some(&configured));
    assert_eq!(editor.app.world.get(content), Some(&group));
    assert_eq!(editor.app.world.get(content), Some(&DEFAULT_FIT));
    assert_eq!(history(editor).undo_len(), transactions + 1);
    Ok(())
}

pub(super) fn axes(editor: &mut Verification, _: &Path) -> VerifyResult {
    if !editor.state.scene_is_2d { click(editor, "Scene2DBtn"); }
    let content = select(editor, CONTENT);
    key(editor, KeyCode::KeyT, ModifiersState::empty());
    crate::control_actions::zoom_camera(&mut editor.state, &mut editor.app, -3.0);
    sync(editor, WIDE);
    assert_eq!([0, 1].map(|axis| frame(editor).layout_axis(content, axis).unwrap().source), [Source::AuthoredRect, Source::SelfFitter]);
    let tree = editor.tree();
    for id in ["CanvasEdit_RectLeft", "CanvasEdit_RectRight"] { assert!(matches!(node(&tree, id).kind, WidgetKind::Button { .. }), "{id}"); }
    let height = node(&tree, "CanvasEdit_RectHeight");
    assert!(matches!(height.kind, WidgetKind::Panel));
    assert_eq!(height.style.border_color, pk::IC_CANVAS);
    assert!(label(&tree, "CanvasEdit_RectHeight::value").contains("📐 250 px"));
    assert!(label(&tree, "RectAuthoredSummary").contains("H 300"));
    let diamond = node(&tree, "scene_view::fit_locked");
    assert_eq!((diamond.style.width, diamond.style.height, diamond.style.corner_radius), (Some(6.), Some(6.), 0.));
    let [x, y] = diamond.style.absolute_pos.unwrap();
    let arrow = node(&tree, "scene_view::fit_arrow");
    let strokes: Vec<_> = arrow.children.iter().map(|&id| tree.get(id).unwrap()).collect();
    assert!(strokes.iter().all(|n| n.style.fill_color == pk::IC_CANVAS && n.style.corner_radius == 0.));
    assert!(strokes.iter().any(|n| {
        let [sx, sy] = n.style.absolute_pos.unwrap();
        sy > y + 6. && (sx + n.style.width.unwrap() / 2. - x - 3.).abs() < 1. && n.style.height.unwrap() >= 5.
    }), "vertical growth shaft below diamond ({x},{y}); strokes: {}", strokes.len());
    assert!(count_nodes(&tree, "scene_view::rect_resize") >= 2, "horizontal resize handles");
    let story = select(editor, STORY);
    assert_eq!([0, 1].map(|axis| frame(editor).layout_axis(story, axis).unwrap().source), [Source::ParentGroup; 2]);
    let tree = editor.tree();
    for field in ["RectPosX", "RectPosY", "RectWidth", "RectHeight"] {
        let id = format!("CanvasEdit_{field}");
        let n = node(&tree, &id);
        assert!(matches!(n.kind, WidgetKind::Panel) && n.style.border_color == pk::WARN, "{field}");
        assert!(label(&tree, &format!("{id}::value")).contains("🔗"), "{field}");
    }
    Ok(())
}

fn attach_conflict(editor: &mut Verification) -> Entity {
    let story = select(editor, STORY);
    add_menu(editor);
    click(editor, "Add2D_ContentSizeFitter");
    pick(editor, "FitterVertPickBtn", 2);
    sync(editor, WIDE);
    story
}

fn issues(editor: &Verification, entity: Entity, kind: Issue) -> Vec<usize> {
    frame(editor).content_fit_issues().iter().filter(|issue| issue.entity == entity && issue.kind == kind).map(|issue| issue.axis).collect()
}

fn warn_count(editor: &Verification, kind: Issue) -> usize {
    let code = format!("{kind:?}");
    editor.state.console_logs.iter().filter(|entry| entry.level == "WARN" && entry.message.contains(&code)).count()
}

fn save_variant(editor: &mut Verification, name: &str) -> VerifyResult {
    let scene = me_scene::capture_scene_snapshot(&mut editor.app.world, name);
    let relative = variant_path(name);
    crate::scene_document::save_scene_document(&editor.state.project_root.join(&relative), &relative, &scene)?;
    Ok(())
}

fn variant_path(name: &str) -> String { format!("{PACK}/scenes/{name}.mscene.ron") }

pub(super) fn conflict(editor: &mut Verification, _: &Path) -> VerifyResult {
    let warnings = warn_count(editor, Issue::LayoutAxisConflict);
    let story = attach_conflict(editor);
    let content = editor.entity(CONTENT);
    assert_eq!(issues(editor, story, Issue::LayoutAxisConflict), [1]);
    assert_eq!(frame(editor).layout_axis(story, 1).unwrap().source, Source::ParentGroup);
    rect(editor, STORY, [30., 60., 260., 20.]);
    for _ in 0..3 { sync(editor, WIDE); }
    assert_eq!(warn_count(editor, Issue::LayoutAxisConflict), warnings + 1);
    assert!(label(&editor.tree(), "FitterDiagBanner").contains("LayoutAxisConflict"));
    save_variant(editor, "Conflict")?;
    click(editor, "Btn_FitterSelectParent");
    assert_eq!(editor.state.selected, Some(content));
    select(editor, STORY);
    let before = history(editor).undo_len();
    click(editor, "Btn_FitterSetUnconstrained");
    sync(editor, WIDE);
    assert!(issues(editor, story, Issue::LayoutAxisConflict).is_empty());
    assert_eq!(history(editor).undo_len(), before + 1);
    save_variant(editor, "ConflictFixed")?;
    undo(editor);
    sync(editor, WIDE);
    assert_eq!(issues(editor, story, Issue::LayoutAxisConflict), [1]);
    Ok(())
}

fn top_rect(x: f32, y: f32, w: f32, h: f32) -> RectTransform {
    RectTransform { anchor_min: [0., 1.], anchor_max: [0., 1.], pivot: [0., 1.], anchored_position: [x, -y], size_delta: [w, h], ..Default::default() }
}

fn spawn(editor: &mut Verification, label: &str, nodes: Vec<CanvasSpawn>) -> Vec<Entity> {
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SpawnCanvas(nodes)] }).expect(label)
}

pub(super) fn cycle(editor: &mut Verification, _: &Path) -> VerifyResult {
    let canvas = editor.entity("Canvas");
    let warnings = warn_count(editor, Issue::LayoutCycleDetected);
    let stretchy = RectTransform { anchor_min: [0., 0.], ..top_rect(0., 0., 80., 30.) };
    let entities = spawn(editor, "Create stretch cycle fixture", vec![
        CanvasSpawn { name: "Cycle_Parent".into(), parent: Some(CanvasSpawnParent::Existing(canvas)), components: vec![Edit::Rect(Some(top_rect(20., 50., 100., 100.))), Edit::ContentSizeFitter(Some(DEFAULT_FIT))], ..Default::default() },
        CanvasSpawn { name: "Cycle_Child".into(), parent: Some(CanvasSpawnParent::Earlier(0)), components: vec![Edit::Rect(Some(stretchy))], ..Default::default() },
    ]);
    let (parent, child) = (entities[0], entities[1]);
    sync(editor, WIDE);
    let solved = geometry(editor, "Cycle_Child");
    assert_eq!(solved[3], 30.);
    for _ in 0..3 { sync(editor, WIDE); rect(editor, "Cycle_Child", solved); }
    assert_eq!(issues(editor, child, Issue::LayoutCycleDetected), [1]);
    assert_eq!(warn_count(editor, Issue::LayoutCycleDetected), warnings + 1);
    save_variant(editor, "Cycle")?;
    choose_entity(editor, parent);
    assert!(label(&editor.tree(), "FitterDiagBanner").contains("LayoutCycleDetected"));
    click(editor, "Btn_FitterSelectCycleChild");
    assert_eq!(editor.state.selected, Some(child));
    assert!(label(&editor.tree(), "RectFitterDiagBanner").contains("LayoutCycleDetected"));
    click(editor, "Btn_FitterSelectCycleParent");
    assert_eq!(editor.state.selected, Some(parent));
    let before = history(editor).undo_len();
    click(editor, "Btn_FitterFixChildAnchor");
    sync(editor, WIDE);
    let fixed = authored(editor, "Cycle_Child");
    assert_eq!((fixed.anchor_min[1], fixed.anchor_max[1], fixed.size_delta[1]), (0.5, 0.5, 30.));
    assert!(issues(editor, child, Issue::LayoutCycleDetected).is_empty());
    assert_eq!(history(editor).undo_len(), before + 1);
    save_variant(editor, "CycleFixed")?;
    undo(editor);
    sync(editor, WIDE);
    assert_eq!(authored(editor, "Cycle_Child"), stretchy);
    assert_eq!(issues(editor, child, Issue::LayoutCycleDetected), [1]);
    Ok(())
}

pub(super) fn roots(editor: &mut Verification, _: &Path) -> VerifyResult {
    let entities = spawn(editor, "Create Canvas root fixture", vec![
        CanvasSpawn { name: "FitCamera".into(), local: LocalTransform { translation: [0., 0., 10.].into(), ..Default::default() },
            components: vec![Edit::Camera(Some(Camera3D { projection: CameraProjection::Orthographic, ..Default::default() }))], ..Default::default() },
        CanvasSpawn { name: "FitRoot".into(), components: vec![Edit::Canvas(Some(UiCanvas::default())), Edit::Scaler(Some(CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1., ..Default::default() })), Edit::Rect(Some(RectTransform { size_delta: [280., 100.], ..Default::default() })),
            Edit::ContentSizeFitter(Some(ContentSizeFitter { horizontal_fit: PreferredSize, ..DEFAULT_FIT }))], ..Default::default() },
        CanvasSpawn { name: "FitRootText".into(), parent: Some(CanvasSpawnParent::Earlier(1)), components: vec![Edit::Rect(Some(top_rect(0., 0., 200., 80.))),
            Edit::Text(Some(UiText { text: "World canvas".into(), ..Default::default() })),
            Edit::LayoutElement(Some(UiLayoutElement { preferred_width: Some(200.), preferred_height: Some(80.), ..Default::default() }))], ..Default::default() },
    ]);
    let root = entities[1];
    choose_entity(editor, root);
    sync(editor, WIDE);
    assert_eq!(frame(editor).root(root).unwrap().local_rect.size().to_array(), [320., 240.]);
    assert_eq!(issues(editor, root, Issue::UnsupportedCanvasRootFitter), [0, 1]);
    assert!(label(&editor.tree(), "FitterDiagBanner").contains("UnsupportedCanvasRootFitter"));
    assert!(find_named_rect(&editor.tree(), "Btn_FitterDisable").is_some());
    save_variant(editor, "OverlayRoot")?;
    pick(editor, "CanvasRenderModePickBtn", 2);
    sync(editor, WIDE);
    assert_eq!(editor.app.world.get::<UiCanvas>(root).unwrap().render_mode, CanvasRenderMode::WorldSpace);
    assert_eq!(frame(editor).root(root).unwrap().local_rect.size().to_array(), [200., 80.]);
    assert!(issues(editor, root, Issue::UnsupportedCanvasRootFitter).is_empty());
    save_variant(editor, "WorldRoot")
}

fn bake_and_undo(editor: &mut Verification, delta_y: f32, variant: &str) -> VerifyResult {
    let entity = select(editor, CONTENT);
    let before = geometry(editor, CONTENT);
    let original = authored(editor, CONTENT);
    let count = history(editor).undo_len();
    menu(editor, &[MENU, "FitterMenu_Bake"]);
    sync(editor, WIDE);
    let baked = authored(editor, CONTENT);
    assert_eq!(baked.size_delta, [original.size_delta[0], delta_y]);
    assert_eq!([baked.anchor_min, baked.anchor_max, baked.pivot], [original.anchor_min, original.anchor_max, original.pivot]);
    assert_eq!(editor.app.world.get::<ContentSizeFitter>(entity), Some(&ContentSizeFitter { enabled: false, ..DEFAULT_FIT }));
    assert_eq!(history(editor).undo_len(), count + 1);
    rect(editor, CONTENT, before);
    save_variant(editor, variant)?;
    undo(editor);
    sync(editor, WIDE);
    assert_eq!(history(editor).undo_len(), count);
    println!("{variant} rectangle before/after/undo {before:?}; authored delta Y {} -> {delta_y} -> {}", original.size_delta[1], original.size_delta[1]);
    assert_eq!(authored(editor, CONTENT), original);
    assert_eq!(editor.app.world.get(entity), Some(&DEFAULT_FIT));
    rect(editor, CONTENT, before);
    Ok(())
}

pub(super) fn restore(editor: &mut Verification, _: &Path) -> VerifyResult {
    select(editor, STORY);
    input(editor, "UiText", LONG);
    sync(editor, WIDE);
    let content = select(editor, CONTENT);
    rect(editor, CONTENT, [20., 50., 280., 270.]);
    let original = authored(editor, CONTENT);
    assert_eq!(original.size_delta[1], 300.);
    for (command, variant, exists) in [("FitterEnableToggle", "Disabled", true), ("FitterMenu_Remove", "Removed", false)] {
        if !exists { click(editor, MENU); }
        click(editor, command);
        sync(editor, WIDE);
        rect(editor, CONTENT, [20., 50., 280., 300.]);
        assert_eq!(authored(editor, CONTENT), original);
        scroll(editor, [140., 0., 1.]);
        assert_eq!(editor.app.world.get::<ContentSizeFitter>(content), exists.then_some(&ContentSizeFitter { enabled: false, ..DEFAULT_FIT }));
        save_variant(editor, variant)?;
        undo(editor);
        sync(editor, WIDE);
        rect(editor, CONTENT, [20., 50., 280., 270.]);
    }
    bake_and_undo(editor, 270., "Baked")?;
    let scroll_entity = editor.entity(SCROLL);
    let stretched = RectTransform { anchor_min: [0., 0.], pivot: [0.5, 0.5], size_delta: [0., 140.], anchored_position: [0., 25.], ..original };
    assert!(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Author stretch without scroll clamp".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: scroll_entity.to_bits(), component: Box::new(Edit::ScrollRect(None)) },
        SceneOp::SetCanvasComponent { entity_bits: content.to_bits(), component: Box::new(Edit::Rect(Some(stretched))) },
    ] }).is_some());
    sync(editor, WIDE);
    rect(editor, CONTENT, [20., -30., 280., 270.]);
    save_variant(editor, "StretchBefore")?;
    bake_and_undo(editor, 110., "StretchBaked")?;
    undo(editor);
    sync(editor, WIDE);
    assert_eq!(authored(editor, CONTENT), original);

    let story = editor.entity(STORY);
    let text_before = editor.app.world.get::<UiText>(story).unwrap().clone();
    let rects_before = author_rects(editor);
    let activation_before = item_activation(editor);
    let undo_redo = (history(editor).undo_labels(), history(editor).redo_labels());
    assert!(!undo_redo.0.is_empty() && !undo_redo.1.is_empty());
    let dirty = editor.state.scene_dirty;
    select(editor, CONTENT);
    for (x, expected) in [(200., [40., 40., 0.]), (280., [0., 0., 1.])] {
        play(editor);
        bottom_scroll(editor);
        wide_hit(editor, x, 23., if x == 200. { "Btn_ShortenPartial" } else { "Btn_ShortenUnder" });
        scroll(editor, expected);
        click(editor, "PlayButton");
        assert!(!editor.state.is_playing);
        sync(editor, WIDE);
        let story = editor.entity(STORY);
        assert_eq!(editor.app.world.get::<UiText>(story), Some(&text_before));
        assert_eq!(item_activation(editor), activation_before);
        let rects_after = author_rects(editor);
        assert!(rects_after == rects_before, "Play/Stop changed authored RectTransforms");
        let content = editor.entity(CONTENT);
        assert_eq!(editor.app.world.get::<ContentSizeFitter>(content), Some(&DEFAULT_FIT));
        assert_eq!(editor.state.selected, Some(content));
        assert_eq!(editor.state.scene_dirty, dirty);
        assert_eq!((history(editor).undo_labels(), history(editor).redo_labels()), undo_redo);
        let e = editor.entity(SCROLL);
        assert_eq!(editor.app.world.get::<ScrollRect>(e).unwrap().normalized_position, [0., 1.]);
        scroll(editor, [110., 0., 1.]);
    }
    Ok(())
}

fn author_rects(editor: &mut Verification) -> std::collections::BTreeMap<String, RectTransform> {
    editor.app.world.query::<(&me_scene::SceneName, &RectTransform)>().iter(&editor.app.world)
        .map(|(name, rect)| (name.0.clone(), *rect)).collect()
}

fn item_activation(editor: &mut Verification) -> [bool; 4] {
    ["Item_0", "Item_1", "Item_2", "Item_3"].map(|name| {
        let entity = editor.entity(name);
        editor.app.world.get::<SceneActive>(entity).is_none_or(|active| active.0)
    })
}

pub(crate) fn set_narrow_inspector(editor: &mut Verification) {
    editor.dimensions = [880, 640];
    set_inspector_width(editor, 200.0);
}

pub(crate) fn set_inspector_width(editor: &mut Verification, width: f32) {
    editor.state.apply_layout(EditorLayout::Default);
    let body = node(&editor.tree(), "InspectorBody").computed_rect;
    let (path, host) = editor.state.dock_split_rects.borrow().iter()
        .filter(|(_, axis, rect)| *axis == me_ui::dock::SplitAxis::Horizontal && rect.x < body.x && rect.x + rect.width >= body.x + body.width - 1.)
        .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, rect)| (path.clone(), *rect)).expect("Inspector dock split");
    let split = center(node(&editor.tree(), &format!("DockSplit_{path}")).computed_rect);
    let available = host.width - crate::dock_host::DOCK_SPLIT_PX;
    let ratio = (available - width + 0.5) / available;
    drag(editor, split, [host.x + ratio * host.width, split[1]]);
    let tree = editor.tree();
    let body = node(&tree, "InspectorBody").computed_rect;
    assert!((width ..= width + 1.0).contains(&body.width), "Inspector width {}", body.width);
}

pub(super) fn narrow_reopen(editor: &mut Verification, _: &Path) -> VerifyResult {
    attach_conflict(editor);
    set_narrow_inspector(editor);
    let tree = editor.tree();
    let body = node(&tree, "InspectorBody").computed_rect;
    println!("F11 Inspector width {}px at 880x640", body.width);
    for id in ["FitterHorizPickBtn", "FitterVertPickBtn"] {
        let caption = node(&tree, &format!("{id}::caption")).computed_rect;
        let field = node(&tree, id).computed_rect;
        assert!(caption.y + caption.height <= field.y && field.width >= body.width - 40., "{id} caption and full-width lower field");
    }
    for (entity, prefixes) in [
        (STORY, &["FitterResolvedSummary", "UiTextIntrinsicSummary", "RectDrivenBanner", "FitterDiagBanner"][..]),
        (CONTENT, &["FitterResolvedSummary", "RectAuthoredSummary"][..]),
    ] {
        select(editor, entity);
        let tree = editor.tree();
        for prefix in prefixes {
            let rows: Vec<_> = tree.iter().filter(|(_, n)| n.name == *prefix || n.name.starts_with(&format!("{prefix}::line_"))).collect();
            assert!(!rows.is_empty(), "{prefix} at 200px");
            for (_, row) in rows { assert!(row.computed_rect.x + row.computed_rect.width <= body.x + body.width, "{} clips past the Inspector", row.name); }
        }
        assert!(tree.iter().any(|(_, n)| n.name.starts_with("FitterResolvedSummary::line_")), "measurement needs wrapped rows");
    }
    select(editor, STORY);
    let tree = editor.tree();
    let fix = node(&tree, "Btn_FitterSetUnconstrained").computed_rect;
    let parent = node(&tree, "Btn_FitterSelectParent").computed_rect;
    assert_eq!((fix.x, fix.width), (parent.x, parent.width));
    assert!(fix.y + fix.height <= parent.y && parent.x + parent.width <= body.x + body.width);
    click(editor, "Btn_FitterSelectParent");
    let content = editor.entity(CONTENT);
    assert_eq!(editor.state.selected, Some(content));
    click(editor, "FitterVertPickBtn");
    assert!(find_named_rect(&editor.tree(), "CanvasPick_FitterVertPickBtn_2").is_some());
    key(editor, KeyCode::Escape, ModifiersState::empty());
    select(editor, STORY);
    let before = editor.state.insp_scroll;
    click(editor, "Btn_FitterSetUnconstrained");
    assert!(editor.state.insp_scroll > before, "must scroll to expose conflict action");
    sync(editor, WIDE);
    let story = editor.entity(STORY);
    assert!(issues(editor, story, Issue::LayoutAxisConflict).is_empty());

    let main = editor.state.project_root.join(MAIN);
    let source = load_scene_ron(&main)?;
    let meta = me_asset::AssetMeta::sidecar_path(&main);
    let sidecar = fs::read(&meta)?;
    let saved_fit = editor.app.world.get::<ContentSizeFitter>(story).copied().unwrap();
    menu(editor, &["Menu_File", "SaveSceneBtn"]);
    assert!(!editor.state.scene_dirty && fs::read(meta)? == sidecar);
    let saved = load_scene_ron(&main)?;
    assert_eq!(saved.schema_version, me_scene::SCENE_SCHEMA_VERSION);
    let original_content = source.entities.iter().find(|e| e.name == CONTENT).unwrap();
    let saved_content = saved.entities.iter().find(|e| e.name == CONTENT).unwrap();
    assert_eq!((saved_content.rect_transform, saved_content.content_size_fitter), (original_content.rect_transform, original_content.content_size_fitter));
    editor.state.open_scene_document(Path::new(MAIN), &mut editor.app)?;
    sync(editor, WIDE);
    let story = editor.entity(STORY);
    assert_eq!(editor.app.world.get(story), Some(&saved_fit));
    rect(editor, STORY, [30., 60., 260., 20.]);
    rect(editor, CONTENT, [20., 50., 280., 250.]);
    assert!(!editor.state.scene_dirty);
    Ok(())
}
