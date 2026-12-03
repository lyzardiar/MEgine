use super::{Probe, Result, asset, message, require};
use super::input::CTRL;
use crate::physics_2d::composite::{ADD, AUTHOR_OUTLINE, CHANGE, CLEAR, LOCATE, LOCATE_MEMBER, MEMBERS};
use crate::physics_2d::composite_picker::{APPLY, OPTION};
use me_ecs::LocalTransform;
use me_physics::{Collider2D, CompositeCollider2D, RuntimeBodyBinding};
use me_scene::{SceneName, capture_scene_document, format::SCENE_SCHEMA_VERSION};
use serde_json::json;
use std::fs;
use winit::keyboard::{KeyCode, ModifiersState};

const GROUP_A: u64 = 101;
const GROUP_B: u64 = 102;
const SOURCE_A: u64 = 103;
const SOURCE_B: u64 = 104;
const SENSOR: u64 = 105;
const GROUP_NAME: &str = "Assembly Group With A Deliberately Long Stable Reference";
const POINT_A: [f32; 2] = [0.5, 0.0];
const POINT_B: [f32; 2] = [3.5, 0.0];

pub(super) fn fixture() -> String {
    format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "CO-07 authoring", physics_2d: (gravity: (0.0, 0.0)), entities: [
        (stable_id: {GROUP_A}, name: "{GROUP_NAME}", tag: "", sibling_index: 0, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
        (stable_id: {GROUP_B}, name: "Second Assembly", tag: "", sibling_index: 1, translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
        (stable_id: {SOURCE_A}, name: "A very long first authored source name used to exercise actual Inspector wrapping", tag: "", sibling_index: 2,
            translation: (1.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            collider_2d: Some((shape: Cuboid(half_extents: (1.0, 0.5)), friction: 0.375, restitution: 0.125, density: 0.75, collision_mask: 5))),
        (stable_id: {SOURCE_B}, name: "B second authored source", tag: "", sibling_index: 3,
            translation: (3.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            collider_2d: Some((shape: Cuboid(half_extents: (1.0, 0.5)), friction: 0.625, restitution: 0.25, density: 1.25, collision_mask: 3))),
        (stable_id: {SENSOR}, name: "C sensor rejected as a member", tag: "", sibling_index: 4,
            translation: (30.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), collider_2d: Some((is_sensor: true))),
    ])"#)
}

pub(super) fn add_group(probe: &mut Probe, id: u64) -> Result {
    probe.select(id)?;
    probe.reveal("OpenAddCompBtn")?;
    probe.click("OpenAddCompBtn")?;
    probe.hover("MenuSub_comp-physics-2d")?;
    probe.click(ADD)?;
    let entity = probe.entity(id)?;
    require(probe.editor.app.world.get::<CompositeCollider2D>(entity).is_some(), || format!("Add Component did not create group #{id}"))
}

pub(super) fn choose(probe: &mut Probe, id: u64) -> Result { probe.click(&format!("{OPTION}{id}")) }
pub(super) fn apply(probe: &mut Probe) -> Result { probe.click(APPLY) }

pub(super) fn expect_bound(probe: &mut Probe, source: u64, target: u64) -> Result {
    let entity = probe.entity(target)?;
    let actual = probe.binding(source)?;
    require(actual == RuntimeBodyBinding::Entity { entity, stable_id: target }, || format!("#{source} should bind to #{target}, got {actual:?}"))
}

fn expect_unbound(probe: &mut Probe, source: u64) -> Result {
    require(probe.binding(source)? == RuntimeBodyBinding::Unassigned, || format!("#{source} still has an authored binding"))
}

fn expect_missing(probe: &mut Probe, source: u64, missing: u64) -> Result {
    let actual = probe.binding(source)?;
    require(actual == RuntimeBodyBinding::Missing(missing), || format!("#{source}: expected missing #{missing}, got {actual:?}"))
}

fn checkpoint(probe: &mut Probe, label: &str) -> Result { probe.checkpoint(label, &[GROUP_A, GROUP_B], &[SOURCE_A, SOURCE_B, SENSOR]) }

fn collider(probe: &mut Probe, id: u64) -> Result<Collider2D> {
    let entity = probe.entity(id)?;
    probe.editor.app.world.get::<Collider2D>(entity).cloned().ok_or_else(|| format!("missing collider on #{id}"))
}

pub(super) fn run(probe: &mut Probe) -> Result {
    probe.open(&asset(probe, "author.mscene.ron"))?;
    let originals = [collider(probe, SOURCE_A)?, collider(probe, SOURCE_B)?];
    add_group(probe, GROUP_A)?;
    probe.expect_history([1, 0])?;
    probe.text_contains("P2CompositeGroupStatus", "Empty")?;
    add_group(probe, GROUP_B)?;
    probe.expect_history([2, 0])?;
    probe.select(GROUP_A)?;
    probe.control(MEMBERS)?;
    choose(probe, SOURCE_A)?;
    choose(probe, SOURCE_B)?;
    checkpoint(probe, "01-batch-draft")?;
    probe.expect_history([2, 0])?;
    expect_unbound(probe, SOURCE_A)?;
    expect_unbound(probe, SOURCE_B)?;
    probe.key(KeyCode::Escape, ModifiersState::empty());
    require(probe.editor.state.open_menu == crate::state::OpenMenu::None, || "Escape did not cancel the member draft".into())?;
    probe.expect_history([2, 0])?;
    expect_unbound(probe, SOURCE_A)?;
    expect_unbound(probe, SOURCE_B)?;
    checkpoint(probe, "01a-batch-cancelled")?;

    probe.control(MEMBERS)?;
    probe.rejected_option(&format!("{OPTION}{SENSOR}"))?;
    probe.text_contains(&format!("{OPTION}{SENSOR}"), "Sensor")?;
    checkpoint(probe, "01b-rejected-sensor")?;
    choose(probe, SOURCE_A)?;
    choose(probe, SOURCE_B)?;
    apply(probe)?;
    probe.expect_history([3, 0])?;
    expect_bound(probe, SOURCE_A, GROUP_A)?;
    expect_bound(probe, SOURCE_B, GROUP_A)?;
    expect_unbound(probe, SENSOR)?;
    require(probe.preview_owners(POINT_A) == [GROUP_A] && probe.preview_owners(POINT_B) == [GROUP_A], || "batch did not publish the two sources under the group".into())?;
    probe.text_contains("P2CompositeGroupStatus", "Active")?;
    probe.expect_wrap(&format!("P2CompositeMemberName_{SOURCE_A}"))?;
    checkpoint(probe, "02-batch-applied")?;

    probe.control(&format!("{LOCATE_MEMBER}{SOURCE_B}"))?;
    require(probe.selected() == Some(SOURCE_B), || "Locate Member did not select the stable source".into())?;
    probe.expect_history([3, 0])?;
    probe.text_contains("P2CompositeSourceStatus", "Consumed by group")?;
    probe.control(AUTHOR_OUTLINE)?;
    probe.expect_history([3, 0])?;
    checkpoint(probe, "03-source-outline")?;
    probe.expect_scene_strokes(&["Outer", "Authored"], &["Fallback"])?;
    probe.control(LOCATE)?;
    require(probe.selected() == Some(GROUP_A), || "Locate Group did not select the stable group".into())?;
    probe.expect_history([3, 0])?;

    probe.select(SOURCE_B)?;
    probe.control(CHANGE)?;
    choose(probe, GROUP_A)?;
    apply(probe)?;
    probe.expect_history([3, 0])?;
    expect_bound(probe, SOURCE_B, GROUP_A)?;
    probe.control(CHANGE)?;
    choose(probe, GROUP_B)?;
    apply(probe)?;
    probe.expect_history([4, 0])?;
    expect_bound(probe, SOURCE_B, GROUP_B)?;
    require(probe.preview_owners(POINT_B) == [GROUP_B], || "change group did not publish the new owner".into())?;
    checkpoint(probe, "04-changed-group")?;

    probe.control(CLEAR)?;
    probe.expect_history([5, 0])?;
    expect_unbound(probe, SOURCE_B)?;
    probe.text_contains("P2CompositeGroupReference", "Unassigned")?;
    require(probe.preview_owners(POINT_B) == [SOURCE_B], || "clear did not restore independent ownership".into())?;
    checkpoint(probe, "05-cleared-group")?;
    undo(probe, [4, 1])?;
    expect_bound(probe, SOURCE_B, GROUP_B)?;
    undo(probe, [3, 2])?;
    expect_bound(probe, SOURCE_B, GROUP_A)?;
    redo(probe, [4, 1])?;
    expect_bound(probe, SOURCE_B, GROUP_B)?;
    redo(probe, [5, 0])?;
    expect_unbound(probe, SOURCE_B)?;
    undo(probe, [4, 1])?;

    play(probe)?;
    let same_name = deletion(probe)?;
    require([collider(probe, SOURCE_A)?, collider(probe, SOURCE_B)?] == originals, || "authoring changed source Collider2D fields".into())?;
    reopen(probe, same_name, &originals)
}

fn undo(probe: &mut Probe, history: [usize; 2]) -> Result { probe.key(KeyCode::KeyZ, CTRL); probe.expect_history(history) }
fn redo(probe: &mut Probe, history: [usize; 2]) -> Result { probe.key(KeyCode::KeyY, CTRL); probe.expect_history(history) }

fn play(probe: &mut Probe) -> Result {
    use super::input::node_rect;
    let center = |rect: me_ui::UiRect| [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    probe.select(GROUP_A)?;
    let members = center(node_rect(&probe.reveal(MEMBERS)?, MEMBERS)?);
    probe.select(SOURCE_A)?;
    let change = center(node_rect(&probe.reveal(CHANGE)?, CHANGE)?);
    let clear = center(node_rect(&probe.reveal(CLEAR)?, CLEAR)?);
    let history = probe.history();
    checkpoint(probe, "06-before-play")?;
    probe.key(KeyCode::KeyP, CTRL);
    require(probe.editor.state.is_playing && !probe.editor.state.is_paused && probe.fixed_step() == 0, || "Ctrl+P did not start Play at fixed step 0".into())?;
    probe.select(SOURCE_A)?;
    probe.blocked(CHANGE, change)?;
    probe.blocked(CLEAR, clear)?;
    expect_bound(probe, SOURCE_A, GROUP_A)?;
    probe.check_read_only_tab_order(LOCATE, &[CHANGE, CLEAR])?;
    probe.control(LOCATE)?;
    require(probe.selected() == Some(GROUP_A), || "read-only Locate Group stopped locating the target".into())?;
    probe.blocked(MEMBERS, members)?;
    probe.select(SOURCE_A)?;
    checkpoint(probe, "07-play-read-only")?;
    let generation = probe.generation(GROUP_A)?;

    // Stage a runtime pose, as a script could, then advance through the Editor's Step shortcut.
    let entity = probe.entity(SOURCE_A)?;
    let translation = probe.editor.app.world.get::<LocalTransform>(entity).ok_or("Play source transform missing")?.translation;
    probe.editor.app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] += 10.0;
    probe.steps.push(json!({"input": "runtime_pose", "source": SOURCE_A, "delta": [10.0, 0.0, 0.0]}));
    probe.key(KeyCode::KeyP, CTRL | ModifiersState::ALT);
    require(probe.editor.state.is_paused && probe.editor.state.play_step_count == 1 && probe.fixed_step() == 1, || "Editor did not pause at fixed step 1".into())?;
    probe.blocked(CHANGE, change)?;
    require(probe.preview_owners(POINT_A).is_empty() && probe.preview_owners([10.5, 0.0]) == [GROUP_A], || "Play source move did not republish the union".into())?;
    require(probe.generation(GROUP_A)? > generation, || "Play source move did not advance the published generation".into())?;
    checkpoint(probe, "08-paused-runtime-geometry")?;

    probe.key(KeyCode::KeyP, CTRL);
    require(!probe.editor.state.is_playing, || "Ctrl+P did not Stop".into())?;
    probe.expect_history(history)?;
    let entity = probe.entity(SOURCE_A)?;
    require(probe.editor.app.world.get::<LocalTransform>(entity).is_some_and(|local| local.translation == translation), || "Stop did not restore the source transform".into())?;
    expect_bound(probe, SOURCE_A, GROUP_A)?;
    require(probe.preview_owners(POINT_A) == [GROUP_A] && probe.preview_owners([10.5, 0.0]).is_empty(), || "Stop did not restore author geometry".into())?;
    checkpoint(probe, "09-stop-restored")
}

fn deletion(probe: &mut Probe) -> Result<u64> {
    probe.select(GROUP_A)?;
    probe.key(KeyCode::Delete, ModifiersState::empty());
    probe.expect_history([5, 0])?;
    require(probe.entity(GROUP_A).is_err(), || "Delete did not remove the group".into())?;
    expect_missing(probe, SOURCE_A, GROUP_A)?;
    probe.select(SOURCE_A)?;
    probe.text_contains("P2CompositeGroupReference", &format!("#{GROUP_A}"))?;
    probe.text_contains("P2CompositeSourceReason", "Group missing")?;
    require(probe.preview_owners(POINT_A) == [SOURCE_A], || "deleted group left a published owner".into())?;
    checkpoint(probe, "10-deleted-missing")?;
    probe.expect_scene_strokes(&["Fallback"], &["Outer", "Authored"])?;

    undo(probe, [4, 1])?;
    expect_bound(probe, SOURCE_A, GROUP_A)?;
    require(probe.preview_owners(POINT_A) == [GROUP_A], || "Undo did not restore group ownership".into())?;
    checkpoint(probe, "11-undo-original-id")?;
    redo(probe, [5, 0])?;
    expect_missing(probe, SOURCE_A, GROUP_A)?;

    probe.key(KeyCode::KeyN, CTRL | ModifiersState::SHIFT);
    probe.expect_history([6, 0])?;
    let replacement = probe.editor.state.selected.ok_or("Create Empty selected no replacement")?;
    probe.click(&format!("EntityRow_{}", replacement.to_bits()))?;
    probe.key(KeyCode::F2, ModifiersState::empty());
    require(probe.editor.state.focused_input == crate::state::FocusedInput::HierarchyRename, || "F2 did not focus the rename field".into())?;
    for _ in 0..probe.editor.state.rename_draft.chars().count() { probe.editor.key(KeyCode::Backspace, ModifiersState::empty()); }
    probe.editor.text(GROUP_NAME);
    probe.steps.push(json!({"input": "ime_commit", "text": GROUP_NAME}));
    probe.key(KeyCode::Enter, ModifiersState::empty());
    probe.expect_history([7, 0])?;
    let world = &mut probe.editor.app.world;
    require(world.get::<SceneName>(replacement).is_some_and(|name| name.0 == GROUP_NAME), || "F2 did not rename the replacement to the exact original name".into())?;
    // Scene documents assign an ID to newly created objects after their first capture.
    capture_scene_document(world, "CO-07 replacement identity");
    let replacement = probe.stable(replacement).ok_or("replacement has no stable ID")?;
    require(replacement != GROUP_A, || "same-name replacement reused the missing ID".into())?;
    add_group(probe, replacement)?;
    probe.expect_history([8, 0])?;
    expect_missing(probe, SOURCE_A, GROUP_A)?;
    probe.select(SOURCE_A)?;
    require(probe.preview_owners(POINT_A) == [SOURCE_A], || "same-name replacement captured the old source".into())?;
    probe.checkpoint("12-same-name-not-rebound", &[GROUP_A, GROUP_B, replacement], &[SOURCE_A, SOURCE_B])?;
    for history in [[7, 1], [6, 2], [5, 3], [4, 4]] { undo(probe, history)?; }
    expect_bound(probe, SOURCE_A, GROUP_A)?;
    require(probe.preview_owners(POINT_A) == [GROUP_A], || "Undo from the same-name replacement did not re-publish the original ID".into())?;
    probe.checkpoint("12b-undo-after-same-name", &[GROUP_A, GROUP_B, replacement], &[SOURCE_A, SOURCE_B])?;
    for history in [[5, 3], [6, 2], [7, 1], [8, 0]] { redo(probe, history)?; }
    expect_missing(probe, SOURCE_A, GROUP_A)?;
    Ok(replacement)
}

fn reopen(probe: &mut Probe, replacement: u64, originals: &[Collider2D; 2]) -> Result {
    let ron = asset(probe, "author.mscene.ron");
    probe.key(KeyCode::KeyS, CTRL);
    let text = fs::read_to_string(&ron).map_err(message)?;
    require(!probe.editor.state.scene_dirty && text.contains("composite_collider_2d") && text.contains("composite_member_2d"), || "Editor RON save did not write the composite fields".into())?;
    let bin = asset(probe, "author-saved.mscene.bin");
    let snapshot = capture_scene_document(&mut probe.editor.app.world, "CO-07 authoring");
    crate::scene_document::save_scene_document(&bin, "assets/author-saved.mscene.bin", &snapshot).map_err(message)?;
    let magic = format!("MSCENE{SCENE_SCHEMA_VERSION:02}");
    let bytes = fs::read(&bin).map_err(message)?;
    require(magic != "MSCENE41" && bytes.starts_with(magic.as_bytes()), || format!("expected current binary header {magic}"))?;
    for (kind, path) in [("ron", ron), ("bin", bin)] {
        probe.open(&path)?;
        probe.expect_history([0, 0])?;
        expect_missing(probe, SOURCE_A, GROUP_A)?;
        expect_bound(probe, SOURCE_B, GROUP_B)?;
        let recreated = probe.entity(replacement)?;
        require(probe.editor.app.world.get::<SceneName>(recreated).is_some_and(|name| name.0 == GROUP_NAME), || "reopen lost the same-name replacement".into())?;
        require([collider(probe, SOURCE_A)?, collider(probe, SOURCE_B)?] == *originals, || format!("{kind} reopen changed authored collider fields"))?;
        require(probe.preview_owners(POINT_A) == [SOURCE_A] && probe.preview_owners(POINT_B) == [GROUP_B], || format!("{kind} reopen changed queries at frame 0"))?;
        probe.select(SOURCE_A)?;
        probe.checkpoint(&format!("13-reopened-{kind}"), &[GROUP_A, GROUP_B, replacement], &[SOURCE_A, SOURCE_B])?;
    }
    Ok(())
}
