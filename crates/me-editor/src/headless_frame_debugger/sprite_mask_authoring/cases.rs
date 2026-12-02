use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_render::SpriteMaskIssue;
use me_ui::WidgetKind;

type Check = fn(&mut Probe) -> Result;
pub(super) const CHECKS: [(&str, Check); 5] = [
    ("200 px range and repair", range),
    ("cutoff drag and draft cancellation", cutoff),
    ("source break, preservation and rebind", source),
    ("Scene selection, aperture and Game isolation", scene),
    ("receiver interaction and Play/Stop", play),
];

const SMALL: [u32; 2] = [320, 180];
const BIG: [u32; 2] = [640, 360];
const M1: [([u32; 2], [u8; 4]); 3] = [([40, 40], G), ([42, 48], G), ([48, 48], K)];
const EMPTY: [([u32; 2], [u8; 4]); 3] = [([40, 40], K), ([42, 48], K), ([48, 48], K)];
const OVERLAP: [([u32; 2], [u8; 4]); 5] = [([46, 48], K), ([50, 48], G), ([58, 48], G), ([70, 48], G), ([82, 48], K)];

fn range(probe: &mut Probe) -> Result {
    probe.open("Range")?;
    probe.select(MASK)?;
    probe.pixels("Default:-2 through Default:2", SMALL, &M1)?;
    let lower_y = probe.center(LOWER_LAYER)?[1];
    let lower_order_y = probe.center(LOWER_ORDER)?[1];
    let upper_y = probe.center(UPPER_LAYER)?[1];
    let upper_order_y = probe.center(UPPER_ORDER)?[1];
    require(lower_y < upper_y && lower_order_y < upper_order_y, "200 px Inspector did not stack lower and upper range rows")?;
    for enabled in [false, true] {
        probe.transaction(if enabled { "enable range" } else { "disable range" }, |p| p.control(RANGE), |a| a.mask.range_enabled = enabled)?;
    }
    probe.transaction("lower layer Gameplay", |p| choose(p, LOWER_LAYER, "Gameplay"), |a| a.mask.lower.sorting_layer = "Gameplay".into())?;
    probe.transaction("upper layer Background", |p| choose(p, UPPER_LAYER, "Background"), |a| a.mask.upper.sorting_layer = "Background".into())?;
    probe.transaction("lower order 3", |p| p.input_number(LOWER_ORDER, "3"), |a| a.mask.lower.order_in_layer = 3)?;
    probe.transaction("upper order -3", |p| p.input_number(UPPER_ORDER, "-3"), |a| a.mask.upper.order_in_layer = -3)?;
    require(probe.author()?.mask.effective_range() == Err(SpriteMaskIssue::SpriteMaskInvalidRange), "reversed author bounds did not remain invalid")?;
    diagnostic(probe, "SpriteMask2D_RangeStatus", "Invalid sorting range", true)?;
    probe.pixels("invalid range contributes no coverage", SMALL, &EMPTY)?;
    probe.transaction("swap reversed boundaries", |p| p.control(SWAP), |a| std::mem::swap(&mut a.mask.lower, &mut a.mask.upper))?;
    require(probe.author()?.mask.effective_range().is_ok_and(|range| range.is_some()), "Swap Bounds did not repair the effective range")?;
    diagnostic(probe, "SpriteMask2D_RangeStatus", "Invalid sorting range", false)?;
    probe.pixels("repaired cross-layer range", SMALL, &M1)?;
    Ok(())
}

fn cutoff(probe: &mut Probe) -> Result {
    probe.open("Threshold")?;
    probe.select(MASK)?;
    let low = [([36, 40], K), ([44, 40], G), ([52, 40], G), ([60, 40], G)];
    probe.pixels("fixture cutoff 0.05", SMALL, &low)?;
    for (name, cancel) in [("Esc", false), ("window focus loss", true)] {
        let before = probe.author()?;
        let history = probe.history();
        let dirty = probe.editor.state.scene_dirty;
        let draft = drag_cutoff(probe)?;
        require((draft - before.mask.alpha_cutoff).abs() > 0.01, format!("{name} setup did not change cutoff draft"))?;
        require(probe.history() == history, "cutoff draft committed before mouse release")?;
        if cancel { probe.editor.controls.handle_window_focus_lost(&mut probe.editor.state, &mut probe.editor.app); }
        else { probe.editor.key(KeyCode::Escape, KEYS); }
        probe.edge(ElementState::Released);
        probe.checkpoint(name)?;
        require(probe.author()? == before && probe.history() == history && probe.editor.state.scene_dirty == dirty,
            format!("{name} did not cancel the cutoff draft with zero transactions"))?;
        require((slider_value(probe)? - before.mask.alpha_cutoff).abs() < 1e-5, format!("{name} left a visible cutoff draft"))?;
    }
    let before = probe.author()?;
    let draft = drag_cutoff(probe)?;
    require(draft.is_finite() && draft > before.mask.alpha_cutoff + 0.01 && draft <= 1.0, format!("unexpected dragged cutoff {draft}"))?;
    probe.transaction_from("cutoff release", before, |p| { p.edge(ElementState::Released); Ok(()) }, |a| a.mask.alpha_cutoff = draft)?;
    probe.pixels("dragged cutoff rejects Alpha 127 and 128", SMALL, &[([36, 40], K), ([44, 40], K), ([52, 40], K), ([60, 40], G)])?;
    let exact = 128.0_f32 / 255.0;
    probe.transaction("cutoff exactly Alpha 128", |p| p.input_number("SpriteMask2D_CutoffValue", &exact.to_string()), |a| a.mask.alpha_cutoff = exact)?;
    probe.pixels("SM-03 Alpha 0 and 127 rejected, 128 and 255 accepted", SMALL, &[([36, 40], K), ([44, 40], K), ([52, 40], G), ([60, 40], G)])?;
    Ok(())
}

fn drag_cutoff(probe: &mut Probe) -> Result<f32> {
    let [x, y] = probe.center(CUTOFF)?;
    let bounds = rect(&probe.editor.tree(), CUTOFF)?;
    probe.move_to([x, y]);
    probe.edge(ElementState::Pressed);
    let end = bounds.x + bounds.width * 0.80;
    probe.move_to([end, y]);
    let value = slider_value(probe)?;
    let expected = (end - bounds.x) / bounds.width;
    probe.steps.push(json!({"name": "cutoff draft", "value": value, "history": probe.history()}));
    require((value - expected).abs() <= 0.00005, format!("cutoff drag displayed {value}, expected {expected:.4}"))?;
    Ok(expected)
}

fn slider_value(probe: &mut Probe) -> Result<f32> {
    Ok(label(&probe.editor.tree(), "SpriteMask2D_CutoffValue::Value")?.parse()?)
}

fn source(probe: &mut Probe) -> Result {
    probe.open("Range")?;
    probe.select(MASK)?;
    let before = probe.author()?;
    require(before.mask.sprite_guid.is_some() && before.mask.sprite_path == SHEET && before.mask.sprite_slice_id == 1, "Range fixture did not author the stable M1 source")?;
    probe.transaction("bind M2 source slice", |p| choose(p, SOURCE, " #2"), |a| a.mask.sprite_slice_id = 2)?;
    let m2 = [([40, 40], G), ([42, 48], K), ([48, 48], G)];
    probe.pixels("M2 aperture at M1 transform", SMALL, &m2)?;

    without_slice(probe, 2, |probe| {
        let bound = probe.author()?;
        let history = probe.history();
        probe.pixels("missing slice contributes no coverage", SMALL, &EMPTY)?;
        diagnostic(probe, "SpriteMask2D_SourceStatus", "Missing Sprite Slice #2", true)?;
        probe.checkpoint("broken binding retained")?;
        require(bound.mask.sprite_guid == before.mask.sprite_guid && bound.mask.sprite_path == SHEET && bound.mask.sprite_slice_id == 2
            && probe.author()? == bound && probe.history() == history, "missing slice rewrote the authored GUID, path, slice or history")?;
        probe.transaction("rebind missing slice to M1", |p| choose(p, SOURCE, " #1"), |a| a.mask.sprite_slice_id = 1)?;
        diagnostic(probe, "SpriteMask2D_SourceStatus", "Missing Sprite Slice", false)?;
        probe.pixels("rebind restores M1 aperture", SMALL, &M1)?;
        Ok(())
    })
}

fn without_slice(probe: &mut Probe, id: u32, check: impl FnOnce(&mut Probe) -> Result) -> Result {
    let sheet = probe.editor.state.project_root.join(SHEET);
    let sidecar = AssetMeta::sidecar_path(&sheet);
    let original_bytes = fs::read(&sidecar)?;
    let mut meta = AssetMeta::read(&sheet, SHEET, ImporterKind::Sprite)?;
    let count = meta.sprite.slices.len();
    meta.sprite.slices.retain(|slice| slice.id != id);
    require(meta.sprite.slices.len() + 1 == count, format!("fixture must have exactly one slice #{id} to remove"))?;
    meta.write(&sheet)?;
    probe.editor.state.refresh_assets();
    let outcome = check(probe);
    fs::write(sidecar, original_bytes)?;
    probe.editor.state.refresh_assets();
    outcome
}

fn scene(probe: &mut Probe) -> Result {
    probe.open("Overlap")?;
    let mask = probe.entity(MASK)?;
    let receiver = probe.entity(RECEIVER)?;
    probe.editor.state.gizmo_mode = me_render::GizmoMode::Translate;
    probe.editor.click(&format!("HierVis_{}", receiver.to_bits()))?;
    require(probe.editor.state.hidden_entities.contains(&receiver.to_bits()), "receiver remained eligible for Scene picking")?;
    let baseline = probe.frame()?;
    let game_small = probe.pixels("SM-03 unselected Game", SMALL, &OVERLAP)?;
    let game_big = probe.pixels("SM-03 unselected Game", BIG, &OVERLAP)?;
    let at = scene_point(probe, [40.5, 40.5])?;
    require(hover_name(&probe.editor.tree(), at[0], at[1]) == "scene_view", format!("Scene pick point {at:?} is occluded by Editor chrome"))?;
    probe.editor.click_at(at);
    require(probe.editor.state.selected == Some(mask), format!("Scene pick at {at:?} did not select M1"))?;
    probe.editor.state.gizmo_mode = me_render::GizmoMode::View;
    let selected = probe.frame()?;
    let tree = probe.editor.tree();
    let range = label(&tree, "SpriteMaskSceneRange")?;
    probe.steps.push(json!({"name": "Scene effective range", "label": range}));
    require(range.contains("Default:-2") && range.contains("Default:2") && range.contains("inclusive"), format!("unexpected Scene range {range:?}"))?;
    let edge = scene_point(probe, [32.0, 39.5])?;
    let body = scene_point(probe, [40.5, 40.5])?;
    let hole_edge = scene_point(probe, [44.0, 46.5])?;
    let hole = scene_point(probe, [46.5, 46.5])?;
    let edge_delta = patch_delta(&baseline, &selected, edge, 3);
    let body_delta = patch_delta(&baseline, &selected, body, 2);
    let hole_edge_delta = patch_delta(&baseline, &selected, hole_edge, 3);
    let hole_delta = patch_delta(&baseline, &selected, hole, 2);
    probe.steps.push(json!({"name": "Scene overlay", "pick": at, "selected": MASK,
        "outline": {"at": edge, "changed_pixels": edge_delta}, "covered": {"at": body, "changed_pixels": body_delta},
        "aperture_edge": {"at": hole_edge, "changed_pixels": hole_edge_delta}, "aperture": {"at": hole, "changed_pixels": hole_delta}}));
    require(edge_delta > 0 && (body_delta > 0 || hole_edge_delta > 0) && hole_delta == 0,
        format!("Scene outline/coverage/aperture edge/aperture changed {edge_delta}/{body_delta}/{hole_edge_delta}/{hole_delta} pixels"))?;
    let game_slot = rect(&probe.editor.tree(), "game_view")?;
    let composite_delta = region_delta(&baseline, &selected, game_slot);
    probe.steps.push(json!({"name": "selected Game composite", "changed_pixels": composite_delta}));
    require(composite_delta == 0, format!("Scene selection changed {composite_delta} pixels inside composited Game"))?;
    require(probe.pixels("SM-03 selected Game", SMALL, &OVERLAP)? == game_small
        && probe.pixels("SM-03 selected Game", BIG, &OVERLAP)? == game_big, "Scene selection changed Game output at a fixture size")?;

    without_slice(probe, 1, |probe| {
        probe.select(RECEIVER)?;
        probe.editor.state.gizmo_mode = me_render::GizmoMode::Translate;
        probe.editor.frame()?;
        let marker = scene_point(probe, [48.0, 48.0])?;
        probe.editor.click_at(marker);
        require(probe.editor.state.selected == Some(mask), "M1 with an unavailable source could not be selected from its Scene marker")?;
        let tree = probe.editor.tree();
        let status = label(&tree, "SpriteMaskSceneTitle")?;
        probe.steps.push(json!({"name": "Scene pick with missing source", "position": marker, "selected": MASK, "status": status}));
        require(status.contains("Missing Sprite slice") && status.contains("No coverage"), format!("unexpected Scene missing-source status {status:?}"))?;
        probe.select(RECEIVER)?;
        probe.select(MASK)?;
        probe.checkpoint("Hierarchy pick with missing source")
    })
}

fn scene_point(probe: &mut Probe, [x, y]: [f32; 2]) -> Result<[f32; 2]> {
    let view = rect(&probe.editor.tree(), "scene_view")?;
    let camera = probe.editor.state.build_scene_camera(view.width / view.height);
    let clip = camera.proj * camera.view * Vec3::new((x - 160.0) / 32.0, (90.0 - y) / 32.0, 0.0).extend(1.0);
    let point = [view.x + (1.0 + clip.x / clip.w) * view.width * 0.5, view.y + (1.0 - clip.y / clip.w) * view.height * 0.5];
    require(view.contains(point[0], point[1]), format!("fixture point ({x}, {y}) projects outside Scene"))?;
    Ok(point)
}

fn patch_delta(before: &RgbaImage, after: &RgbaImage, [x, y]: [f32; 2], radius: u32) -> usize {
    region_delta(before, after, UiRect { x: x.round() - radius as f32, y: y.round() - radius as f32,
        width: (radius * 2 + 1) as f32, height: (radius * 2 + 1) as f32 })
}

fn region_delta(before: &RgbaImage, after: &RgbaImage, rect: UiRect) -> usize {
    let xs = (rect.x.ceil().max(0.0) as u32)..((rect.x + rect.width).floor() as u32).min(before.width());
    let ys = (rect.y.ceil().max(0.0) as u32)..((rect.y + rect.height).floor() as u32).min(before.height());
    ys.flat_map(|y| xs.clone().map(move |x| (x, y))).filter(|&(x, y)| before.get_pixel(x, y) != after.get_pixel(x, y)).count()
}

fn play(probe: &mut Probe) -> Result {
    probe.open("Range")?;
    probe.select(RECEIVER)?;
    probe.transaction("receiver Outside", |p| choose(p, INTERACTION, "Visible Outside"), |a| a.interaction = SpriteMaskInteraction::VisibleOutside)?;
    probe.pixels("Outside uses the complement", SMALL, &[([40, 40], K), ([48, 48], G)])?;
    probe.transaction("receiver None", |p| choose(p, INTERACTION, "None"), |a| a.interaction = SpriteMaskInteraction::None)?;
    probe.pixels("None remains opaque at aperture", SMALL, &[([40, 40], G), ([48, 48], G)])?;
    probe.editor.key(KeyCode::KeyZ, CTRL);
    let restorable = probe.author()?;
    let history = probe.history();
    let dirty = probe.editor.state.scene_dirty;
    require(history == [1, 1] && dirty, format!("Play setup did not retain dirty Undo/Redo history: {history:?}"))?;
    let game = probe.game(SMALL)?;
    probe.editor.click("PlayButton")?;
    require(probe.editor.state.is_playing, "toolbar did not enter Play")?;
    probe.select(RECEIVER)?;
    readonly(probe, INTERACTION)?;
    probe.select(MASK)?;
    for id in [SOURCE, CUTOFF, RANGE, LOWER_LAYER, LOWER_ORDER, UPPER_LAYER, UPPER_ORDER, SWAP] { readonly(probe, id)?; }
    probe.checkpoint("Play author controls read-only")?;
    require(probe.author()? == restorable && probe.game(SMALL)? == game, "Play-mode control clicks changed the runtime mask or Game output")?;
    probe.editor.click("PlayButton")?;
    require(!probe.editor.state.is_playing, "toolbar did not stop Play")?;
    probe.checkpoint("Stop restored authoring")?;
    require(probe.author()? == restorable && probe.history() == history && probe.editor.state.scene_dirty == dirty && probe.game(SMALL)? == game,
        "Stop did not restore authoring, history, dirty state and Game output")?;
    probe.select(RECEIVER)?;
    probe.editor.key(KeyCode::KeyY, CTRL);
    probe.checkpoint("Redo after Stop")?;
    require(probe.author()?.interaction == SpriteMaskInteraction::None && probe.history() == [2, 0], "Redo branch did not remain usable after Stop")?;
    Ok(())
}

fn readonly(probe: &mut Probe, id: &str) -> Result {
    let tree = probe.editor.tree();
    let at = center(rect(&tree, id)?);
    require(rect(&tree, "InspectorBody")?.contains(at[0], at[1]), format!("Play target {id} is outside Inspector"))?;
    let hit = hover_name(&tree, at[0], at[1]);
    let before = probe.author()?;
    let history = probe.history();
    probe.editor.click_at(at);
    probe.steps.push(json!({"name": "Play read-only hit", "control": id, "center": at, "hit": hit}));
    require(probe.editor.state.open_menu == crate::state::OpenMenu::None && probe.editor.state.numeric_field.as_deref() != Some(id)
        && probe.author()? == before && probe.history() == history, format!("{id} opened an editor or mutated state during Play"))
}

fn choose(probe: &mut Probe, field: &str, value: &str) -> Result {
    probe.control(field)?;
    let prefix = format!("CanvasPick_{field}_");
    let tree = probe.editor.tree();
    let rows: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => {
            let row = tree.get(node.parent?)?;
            row.name.starts_with(&prefix).then_some((row.name.as_str(), text))
        }
        _ => None,
    }).collect();
    let id = rows.iter().find(|(_, label)| label.as_str() == value || value.starts_with(' ') && label.ends_with(value))
        .ok_or_else(|| format!("{field} has no option {value:?}; found {:?}", rows.iter().map(|(_, label)| label).collect::<Vec<_>>()))?.0;
    probe.editor.click(id)?;
    probe.steps.push(json!({"picker": field, "option": id, "value": value}));
    Ok(())
}

fn diagnostic(probe: &mut Probe, id: &str, expected: &str, visible: bool) -> Result {
    let tree = probe.editor.tree();
    let inspector = rect(&tree, "InspectorBody")?;
    let status: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(id) => Some((node.computed_rect, text.as_str())),
        _ => None,
    }).collect();
    let lines: Vec<_> = status.iter().map(|&(_, text)| text).collect();
    probe.steps.push(json!({"name": "Inspector diagnostic", "control": id, "visible": visible, "lines": lines}));
    require(if visible {
        status.len() > 1 && lines.join(" ").contains(expected) && status.iter().all(|(line, _)| line.x >= inspector.x && line.x + line.width <= inspector.x + inspector.width + 0.5)
    } else { status.is_empty() }, format!("unexpected {id} diagnostic: {lines:?}"))
}

fn label<'a>(tree: &'a UiTree, id: &str) -> Result<&'a str> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.as_str()),
        _ => None,
    }).ok_or_else(|| format!("missing laid-out label {id}").into())
}
