//! PF-AP-01 through PF-AP-06, using the same editor input controller as the desktop.
mod evidence;
mod recovery;
mod ui;

use super::{BANNER, DUAL, Editor, LEGACY, Report, Result, require, write_prefab};
use super::walkthrough::{keys, record};
use evidence::Observation;
use me_scene::{CanvasEntityBinding, PrefabAsset, SceneOp, TransactionBatch, prefab_diff::PrefabFieldValue};
use std::{fs, path::Path};

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const COLOR: &str = "sprite.color";
const ORDER: &str = "sprite.order_in_layer";
const LONG: &str = "Prefabs/a-long-project-folder-for-prefab-apply-geometry/another-long-folder-for-wrapped-target-path/BannerUnit.prefab.ron";
const FIELD: ui::Entry = ui::Entry::Field("OpenColor_Sprite");
const SPRITE: ui::Entry = ui::Entry::Component("CompMenu_Sprite");

pub(super) const NATIVE_PENDING: &[&str] = &[
    "Native window focus loss and return with an external window",
    "Real DPI scaling and splitter drag to a 200 px Inspector",
    "Native IME/clipboard selection of the source path and visual inspection of wrapping",
];

pub(super) const RULES: &[(&str, &[&str])] = &[
    ("PF-AP-01", &["PF-AP-01.field", "PF-AP-01.inheritance"]),
    ("PF-AP-02", &["PF-AP-02.group", "PF-AP-02.add", "PF-AP-02.remove", "PF-AP-02.reference"]),
    ("PF-AP-03", &["PF-AP-03.all"]),
    ("PF-AP-04", &["PF-AP-04.cancel", "PF-AP-04.escape", "PF-AP-04.outside", "PF-AP-04.selection", "PF-AP-04.play", "PF-AP-04.blur", "PF-AP-04.keyboard", "PF-AP-04.fallback"]),
    ("PF-AP-05", &["PF-AP-05.readonly", "PF-AP-05.retry", "PF-AP-05.conflict", "PF-AP-05.refresh"]),
    ("PF-AP-06", &["PF-AP-06.field", "PF-AP-06.component", "PF-AP-06.all", "PF-AP-06.retry", "PF-AP-06.refresh"]),
];

type Case = (&'static str, fn(&mut Editor, &mut Observation) -> Result, bool);

pub(super) fn verify(editor: &mut Editor, report: &mut Report) -> Result {
    let short = editor.path(BANNER);
    let long = editor.path(LONG);
    let original = evidence::Pair::read(&short)?;
    let mut active = short.clone();
    let cases: &[Case] = &[
        ("PF-AP-01.field", field, false), ("PF-AP-01.inheritance", inheritance, false),
        ("PF-AP-02.group", group, false), ("PF-AP-02.add", add, false), ("PF-AP-02.remove", remove, false), ("PF-AP-02.reference", reference, false),
        ("PF-AP-03.all", all, false),
        ("PF-AP-04.cancel", ui::cancel_button, false), ("PF-AP-04.escape", ui::cancel_escape, false), ("PF-AP-04.outside", ui::cancel_outside, false),
        ("PF-AP-04.selection", ui::cancel_selection, false), ("PF-AP-04.play", ui::play, false),
        ("PF-AP-04.blur", ui::window_blur, false), ("PF-AP-04.keyboard", ui::keyboard, false), ("PF-AP-04.fallback", ui::component_fallback, false),
        ("PF-AP-05.readonly", recovery::read_only, false), ("PF-AP-05.retry", recovery::retry, false),
        ("PF-AP-05.conflict", recovery::conflict, false), ("PF-AP-05.refresh", recovery::refresh, false),
        ("PF-AP-06.field", ui::narrow_field, true), ("PF-AP-06.component", ui::narrow_component, true),
        ("PF-AP-06.all", ui::narrow_all, true), ("PF-AP-06.retry", recovery::retry_narrow, true), ("PF-AP-06.refresh", recovery::refresh_narrow, true),
    ];
    for &(id, run, narrow) in cases {
        let path = if narrow { &long } else { &short };
        let mut observations = Observation::new(id, path.clone());
        let _ = report.check(&[id], || {
            reset(editor, &original, &active, path, narrow)?;
            active.clone_from(path);
            observations.capture(editor, "fixture")?;
            run(editor, &mut observations)
        });
        report.apply.push(observations.finish());
    }
    Ok(())
}

fn reset(editor: &mut Editor, original: &evidence::Pair, from: &Path, to: &Path, narrow: bool) -> Result {
    if to != from {
        fs::create_dir_all(to.parent().ok_or("source lacks parent")?)?;
        fs::rename(from, to)?;
        fs::rename(me_asset::AssetMeta::sidecar_path(from), me_asset::AssetMeta::sidecar_path(to))?;
    }
    original.restore(to)?;
    editor.layout(if narrow { [880, 640] } else { [1600, 900] }, if narrow { 200.0 } else { 360.0 });
    editor.state.prefab_ui.apply = Default::default();
    editor.state.console_logs.clear();
    editor.open(DUAL)
}

fn source(path: &Path) -> Result<PrefabAsset> { Ok(ron::de::from_bytes(&fs::read(path)?)?) }

fn edit(editor: &mut Editor, id: u64, key: &str, value: Option<PrefabFieldValue>) -> Result {
    let entity_bits = editor.entity(id)?.to_bits();
    transaction(editor, SceneOp::SetPrefabField { entity_bits, field_key: key.into(), value })
}

fn transaction(editor: &mut Editor, operation: SceneOp) -> Result {
    require(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Prepare Prefab Apply fixture".into(), ops: vec![operation] }).is_some(),
        "could not prepare an authored override or scene attachment")
}

fn color(editor: &mut Editor, id: u64, value: [f32; 4]) -> Result {
    editor.select(id)?;
    editor.color(value)
}

fn order(editor: &mut Editor) -> Result { editor.number("CanvasEdit_OrderInLayer", "5") }

fn field(editor: &mut Editor, observations: &mut Observation) -> Result { verify_field(editor, observations, true) }
fn inheritance(editor: &mut Editor, observations: &mut Observation) -> Result { verify_field(editor, observations, false) }

fn verify_field(editor: &mut Editor, observations: &mut Observation, right_override: bool) -> Result {
    if right_override { color(editor, 201, GREEN)?; }
    color(editor, 101, RED)?;
    order(editor)?;
    let before = observations.capture(editor, "authored")?;
    FIELD.open(editor)?;
    let details = ui::confirmation(editor, observations, "Apply Field")?;
    require(details.to_ascii_lowercase().contains("color") && !details.to_ascii_lowercase().contains("order in layer"), "field confirmation scope includes an unrelated key")?;
    require(details.contains('→'), "field confirmation needs a source-to-instance value")?;
    require(details.contains("1 overrides to write"), "field confirmation must list one actual override")?;
    before.unchanged(&observations.capture(editor, "confirmed_preview")?)?;
    ui::submit(editor)?;
    let after = observations.capture(editor, "applied")?;
    let mut expected = source_from(&before)?;
    let member = source_member(&mut expected, 11)?;
    member.sprite.as_mut().ok_or("source sprite missing")?.color = RED;
    written(&before, &after, expected, 1, editor)?;
    sprite(&after, 101, RED, 5, &[ORDER])?;
    let right = if right_override { (GREEN, &[COLOR][..]) } else { (RED, &[][..]) };
    sprite(&after, 201, right.0, 0, right.1)
}

fn group(editor: &mut Editor, observations: &mut Observation) -> Result {
    color(editor, 201, GREEN)?;
    color(editor, 101, RED)?;
    order(editor)?;
    editor.click("InspActiveToggle")?;
    let before = observations.capture(editor, "authored")?;
    SPRITE.open(editor)?;
    let details = ui::confirmation(editor, observations, "Apply Component")?.to_ascii_lowercase();
    require(details.contains("color") && details.contains("order in layer") && !details.contains("active →"), "component confirmation omitted a Sprite item or included Active")?;
    require(details.contains("2 overrides to write"), "component confirmation must list two actual overrides")?;
    ui::submit(editor)?;
    let after = observations.capture(editor, "applied")?;
    let mut expected = source_from(&before)?;
    let sprite_value = source_member(&mut expected, 11)?.sprite.as_mut().ok_or("source sprite missing")?;
    sprite_value.color = RED;
    sprite_value.order_in_layer = 5;
    written(&before, &after, expected, 2, editor)?;
    require(!record(&after.scene, 101)?.active && record(&after.scene, 201)?.active, "component Apply overwrote Active or its sibling")?;
    sprite(&after, 101, RED, 5, &["active"])?;
    sprite(&after, 201, GREEN, 5, &[COLOR])
}

fn add(editor: &mut Editor, observations: &mut Observation) -> Result {
    editor.select(101)?;
    editor.click("OpenAddCompBtn")?;
    editor.click("MenuSub_comp-render-2d")?;
    editor.click("AddComp_Light2D")?;
    let before = observations.capture(editor, "added_override")?;
    let authored = record(&before.scene, 101)?.light_2d.clone().ok_or("Light 2D was not added")?;
    ui::Entry::Component("CompMenu_Light2D").open(editor)?;
    let details = ui::confirmation(editor, observations, "Apply Component")?;
    require(details.contains("Add ") && details.to_ascii_lowercase().contains("light"), "confirmation omits Add Light 2D")?;
    ui::impact(&details)?;
    ui::submit(editor)?;
    let after = observations.capture(editor, "applied")?;
    let mut expected = source_from(&before)?;
    source_member(&mut expected, 11)?.light_2d = Some(authored.clone());
    written(&before, &after, expected, 1, editor)?;
    for id in [101, 201] {
        let row = record(&after.scene, id)?;
        require(row.light_2d.as_ref() == Some(&authored), format!("{id} did not receive Light 2D"))?;
        keys(row, &[])?;
    }
    Ok(())
}

fn remove(editor: &mut Editor, observations: &mut Observation) -> Result {
    color(editor, 201, GREEN)?;
    editor.select(101)?;
    edit(editor, 101, "sprite", None)?;
    let before = observations.capture(editor, "removed_override")?;
    ui::Entry::RemovedSprite.open(editor)?;
    let details = ui::confirmation(editor, observations, "Apply Component")?;
    require(details.contains("Remove ") && details.to_ascii_lowercase().contains("sprite"), "confirmation omits Remove Sprite")?;
    ui::impact(&details)?;
    ui::submit(editor)?;
    let after = observations.capture(editor, "applied")?;
    let mut expected = source_from(&before)?;
    source_member(&mut expected, 11)?.sprite = None;
    written(&before, &after, expected, 1, editor)?;
    for id in [101, 201] {
        let row = record(&after.scene, id)?;
        require(row.sprite.is_none(), format!("{id} retained the removed Sprite"))?;
        keys(row, &[])?;
    }
    Ok(())
}

fn reference(editor: &mut Editor, observations: &mut Observation) -> Result {
    editor.select(103)?;
    edit(editor, 103, "ui_canvas.first_selected", Some(PrefabFieldValue::new(&CanvasEntityBinding::Entity(204))?))?;
    let before = observations.capture(editor, "cross_instance_reference")?;
    let entry = ui::Entry::Component("CompMenu_Canvas");
    entry.choose(editor)?;
    ui::blocked(editor, entry.action(), &["first_selected", "first selected"])?;
    before.unchanged(&observations.capture(editor, "blocked")?)
}

fn all(editor: &mut Editor, observations: &mut Observation) -> Result {
    color(editor, 201, GREEN)?;
    color(editor, 101, RED)?;
    order(editor)?;
    let left = editor.select(100)?;
    transaction(editor, SceneOp::SetName { entity_bits: left.to_bits(), name: "Left Scene Name".into() })?;
    let spawned = editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Add scene-only child".into(), ops: vec![SceneOp::Spawn {
        name: "Scene-only Attachment".into(), tag: String::new(), translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3], mesh: None, point_light: None,
    }]}).and_then(|ids| ids.first().copied()).ok_or("scene-only child did not spawn")?;
    transaction(editor, SceneOp::SetParent { entity_bits: spawned.to_bits(), parent_bits: Some(left.to_bits()) })?;
    editor.select(100)?;
    let before = observations.capture(editor, "authored")?;
    let other = evidence::Pair::read(&editor.path(LEGACY))?;
    ui::Entry::All.open(editor)?;
    let details = ui::confirmation(editor, observations, "Apply All")?.to_ascii_lowercase();
    for item in ["kept on instance", "root placement and name", "1 attached scene object", "color", "order in layer", "banner", "2 overrides to write"] {
        require(details.contains(item), format!("Apply All confirmation missing {item}"))?;
    }
    ui::submit(editor)?;
    let after = observations.capture(editor, "applied")?;
    let mut expected = source_from(&before)?;
    let banner = source_member(&mut expected, 11)?.sprite.as_mut().ok_or("source sprite missing")?;
    banner.color = RED;
    banner.order_in_layer = 5;
    written(&before, &after, expected, 2, editor)?;
    let root = record(&after.scene, 100)?;
    require(root.name == "Left Scene Name" && root.translation == [-2.0, 0.0, 0.0], "Apply All altered protected root placement or name")?;
    require(after.scene.entities.iter().any(|row| row.name == "Scene-only Attachment" && row.parent_id == Some(100) && row.prefab_link.is_none()),
        "scene-only child was moved, linked, or lost")?;
    require(evidence::Pair::read(&editor.path(LEGACY))? == other, "Apply All modified a second Prefab pair")?;
    keys(root, &["name"])?;
    sprite(&after, 101, RED, 5, &[])?;
    sprite(&after, 201, GREEN, 5, &[COLOR])
}

fn written(before: &evidence::Snapshot, after: &evidence::Snapshot, expected: PrefabAsset, count: usize, editor: &mut Editor) -> Result {
    require(before.pair.source != after.pair.source && before.pair.meta == after.pair.meta && before.inventory == after.inventory,
        "Apply did not update exactly the intended source with its original sidecar")?;
    let template = source_from(after)?;
    require(template.schema_version == me_scene::format::SCENE_SCHEMA_VERSION, "Apply did not write the current schema")?;
    let expected = me_scene::upgrade_prefab(expected)?;
    require(template.name == expected.name && template.entities == expected.entities,
        "source RON contains unexpected authoring changes")?;
    require(before.history["undo_stack"] == after.history["undo_stack"] && before.history["redo_stack"] == after.history["redo_stack"] && after.history["dirty"] == true,
        "Apply changed scene transaction history or did not mark the scene dirty")?;
    let tree = editor.tree();
    let applied = format!("Applied {count} override");
    require(ui::visible_text(&tree).contains(&applied) || editor.state.console_logs.iter().any(|line| line.message.contains(&applied)),
        format!("success feedback missing {applied}"))
}

fn source_from(snapshot: &evidence::Snapshot) -> Result<PrefabAsset> { Ok(ron::de::from_bytes(&snapshot.pair.source)?) }

fn source_member(prefab: &mut PrefabAsset, id: u64) -> Result<&mut me_scene::EntityRecord> {
    prefab.entities.iter_mut().find(|row| row.stable_id == id).ok_or_else(|| format!("missing source member {id}").into())
}

fn sprite(snapshot: &evidence::Snapshot, id: u64, color: [f32; 4], order: i32, overrides: &[&str]) -> Result {
    let row = record(&snapshot.scene, id)?;
    let actual = row.sprite.as_ref().ok_or("instance sprite missing")?;
    require(actual.color == color && i32::from(actual.order_in_layer) == order, format!("{id} wrong sprite color/order"))?;
    keys(row, overrides)
}
