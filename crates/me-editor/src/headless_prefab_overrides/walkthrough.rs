use super::{BANNER, DUAL, Editor, LEGACY, LEGACY_SCENE, LEFT, RIGHT, Report, Result, require, write_prefab};
use super::editor::{find, label, node};
use super::pixels::{self, Frames, SIZES, Stage};
use crate::theme_ext::pk;
use me_ecs::Entity;
use me_scene::{PrefabAsset, PrefabSourceState, SceneAsset, UiCanvas, UiNavigation};
use me_scene::format::{EntityRecord, load_scene_bin, load_scene_ron, save_scene_bin};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
const COLOR: &str = "sprite.color";
const ORDER: &str = "sprite.order_in_layer";
const SCALE: &str = "transform.scale";

pub(super) fn dual(editor: &mut Editor, output: &Path, report: &mut Report) -> Result {
    editor.open(DUAL)?;
    let _ = report.check(&["T0", "PF-00"], || {
        for ids in [LEFT, RIGHT] {
            for id in ids {
                let entity = editor.entity(id)?;
                require(node(&editor.tree(), &format!("EntityRow_{}::ic", entity.to_bits()))?.style.text_color == pk::PREFAB_BLUE,
                    format!("Hierarchy {id} lacks the resolved Prefab icon"))?;
            }
            banner(editor, ids[0], "Overrides (1)")?;
            editor.field("Fold_Transform", "Scrub_Pos_Y")?;
            let tree = editor.tree();
            require(tree.iter().any(|(_, widget)| widget.name.ends_with("::placement_pin")), "root placement pin missing")?;
            require(find(&tree, "RevertField_transform.translation").is_none(), "root placement shows a regular revert")?;
            marker(editor, "name", true)?;
            banner(editor, ids[1], "Overrides (1)")?;
            binding(editor, ids)?;
        }
        checkpoint(editor, Stage::Initial, [0, 0], false)?;
        Ok(())
    });

    let _ = report.check(&["T1", "PF-01"], || {
        editor.select(101)?;
        editor.color(RED)?;
        editor.number("CanvasEdit_OrderInLayer", "5")?;
        editor.click("PrefabSelectRootBtn")?;
        let left = editor.entity(100)?;
        require(editor.state.selected == Some(left), "Root button did not select 100")?;
        editor.scale_xy(left)?;
        editor.select(201)?;
        editor.color(GREEN)?;
        editor.click("InspActiveToggle")?;
        banner(editor, 101, "Overrides (4)")?;
        marker(editor, COLOR, true)?;
        marker(editor, ORDER, true)?;
        banner(editor, 201, "Overrides (3)")?;
        marker(editor, "active", true)?;
        marker(editor, COLOR, true)?;
        marker(editor, ORDER, false)?;
        checkpoint(editor, Stage::Hidden, [5, 0], true)
    });

    let _ = report.check(&["T2a"], || {
        editor.select(201)?;
        let before = editor.scene();
        let history = editor.history_receipt();
        editor.number("CanvasEdit_OrderInLayer", "0")?;
        editor.field("Fold_Transform", "Scrub_Pos_Y")?;
        editor.number("Scrub_Pos_Y", "-0.0")?;
        require(editor.scene() == before && editor.history_receipt() == history, "equivalent input changed scene or history")?;
        checkpoint(editor, Stage::Hidden, [5, 0], true)
    });

    let _ = report.check(&["T2b"], || {
        editor.select(201)?;
        editor.click("InspActiveToggle")?;
        banner(editor, 201, "Overrides (2)")?;
        marker(editor, "active", false)?;
        checkpoint(editor, Stage::Active, [6, 0], true)
    });

    let _ = report.check(&["T3", "PF-03"], || {
        editor.select(101)?;
        editor.field("Fold_Sprite", "RevertField_sprite.color")?;
        editor.click("RevertField_sprite.color")?;
        banner(editor, 101, "Overrides (3)")?;
        marker(editor, COLOR, false)?;
        marker(editor, ORDER, true)?;
        checkpoint(editor, Stage::Field, [7, 0], true)
    });
    let _ = report.check(&["T4", "PF-04"], || {
        editor.select(101)?;
        editor.click("CompMenu_Sprite")?;
        editor.click("CompCtx_RevertComp")?;
        banner(editor, 101, "Overrides (2)")?;
        marker(editor, ORDER, false)?;
        checkpoint(editor, Stage::Component, [8, 0], true)
    });
    for (id, key, stage, undo, redo, count) in [
        ("T5.1", KeyCode::KeyZ, Stage::Field, 7, 1, 3), ("T5.2", KeyCode::KeyZ, Stage::Active, 6, 2, 4),
        ("T5.3", KeyCode::KeyY, Stage::Field, 7, 1, 3), ("T5.4", KeyCode::KeyY, Stage::Component, 8, 0, 2),
    ] {
        let _ = report.check(&[id], || {
            editor.shortcut(key);
            banner(editor, 101, &format!("Overrides ({count})"))?;
            marker(editor, COLOR, matches!(stage, Stage::Active))?;
            marker(editor, ORDER, !matches!(stage, Stage::Component))?;
            checkpoint(editor, stage, [undo, redo], true)
        });
    }

    let evolved = report.check(&["T6"], || {
        let path = editor.path(BANNER);
        let mut source: PrefabAsset = ron::from_str(&fs::read_to_string(&path)?)?;
        let banner_source = source.entities.iter_mut().find(|record| record.stable_id == 11).ok_or("source ID 11 missing")?;
        banner_source.translation[1] = 0.75;
        banner_source.sprite.as_mut().ok_or("source sprite missing")?.color = YELLOW;
        write_prefab(&path, &source)?;
        editor.state.reload_prefab_sources(&mut editor.app);
        editor.select(201)?;
        editor.click("PrefabSelectAssetBtn")?;
        node(&editor.tree(), "ProjectMain")?;
        let right = editor.entity(201)?;
        require(editor.state.selected_asset.as_deref() == Some(path.as_path()) && editor.state.inspected_entity() == Some(right),
            "Select did not locate the source while preserving the selected instance")?;
        let scene = editor.scene();
        materialized(&scene, Stage::Evolved)?;
        editor.history_is(8, 0, true)?;
        Ok((scene, pixels::capture(editor, Stage::Evolved)?))
    });

    let t7 = report.check(&["T7"], || export(editor, output, evolved.as_ref().ok()));
    let (receipt, t7_scene, t7_frames) = t7?;
    report.t7 = Some(receipt);
    unavailable(editor, report, &t7_scene, &t7_frames)
}

fn checkpoint(editor: &mut Editor, stage: Stage, [undo, redo]: [usize; 2], dirty: bool) -> Result {
    editor.history_is(undo, redo, dirty)?;
    materialized(&editor.scene(), stage)?;
    pixels::capture(editor, stage)?;
    Ok(())
}

pub(super) fn record(scene: &SceneAsset, id: u64) -> Result<&EntityRecord> {
    scene.entities.iter().find(|record| record.stable_id == id).ok_or_else(|| format!("missing authored record {id}").into())
}

pub(super) fn keys(record: &EntityRecord, expected: &[&str]) -> Result {
    let link = record.prefab_link.as_ref().ok_or_else(|| format!("record {} missing Prefab link", record.stable_id))?;
    let actual: Vec<_> = link.overridden_fields.iter().map(String::as_str).collect();
    require(actual == expected, format!("record {} keys {actual:?}, expected {expected:?}", record.stable_id))
}

fn materialized(scene: &SceneAsset, stage: Stage) -> Result {
    use Stage::*;
    let (left_color, order, left_keys) = match stage {
        Active | Hidden => (RED, 5, &[COLOR, ORDER][..]),
        Field => (BLUE, 5, &[ORDER][..]),
        Evolved => (YELLOW, 0, &[][..]),
        Initial | Component => (BLUE, 0, &[][..]),
    };
    let scaled = !matches!(stage, Initial);
    let y = if matches!(stage, Evolved) { 0.75 } else { 0.0 };
    let right_color = if scaled { GREEN } else { BLUE };
    let right_active = !matches!(stage, Hidden);
    for (ids, x, scale, color, order, active, fields) in [
        (LEFT, -2.0, if scaled { 1.5 } else { 1.0 }, left_color, order, true, left_keys),
        (RIGHT, 2.0, 1.0, right_color, 0, right_active, if !right_active { &["active", COLOR][..] } else if scaled { &[COLOR][..] } else { &[][..] }),
    ] {
        let root = record(scene, ids[0])?;
        let banner = record(scene, ids[1])?;
        require(root.translation == [x, 0.0, 0.0] && root.scale == [scale, scale, 1.0], format!("root {} transform changed", ids[0]))?;
        let sprite = banner.sprite.as_ref().ok_or("Banner lost Sprite Renderer")?;
        require(banner.translation == [0.0, y, 0.0] && banner.active == active && sprite.color == color && sprite.order_in_layer == order,
            format!("Banner {} incorrect transform, active, color or order", ids[1]))?;
        for (offset, id) in ids.into_iter().enumerate() {
            let row = record(scene, id)?;
            let expected = match offset { 0 if scale != 1.0 => &["name", SCALE][..], 0 => &["name"][..], 1 => fields, _ => &[][..] };
            keys(row, expected)?;
            let link = row.prefab_link.as_ref().ok_or("missing Prefab link")?;
            require(link.instance_root_id == ids[0] && link.source_entity_id == 10 + offset as u64 && link.source.path == format!("{}/{BANNER}", super::FIXTURE),
                format!("{id} links to wrong source member"))?;
        }
    }
    Ok(())
}

pub(super) fn binding(editor: &mut Editor, ids: [u64; 5]) -> Result {
    let canvas = editor.entity(ids[3])?;
    let button = editor.entity(ids[4])?;
    let canvas = editor.app.world.get::<UiCanvas>(canvas).ok_or("missing HUD canvas")?;
    let nav = editor.app.world.get::<UiNavigation>(button).ok_or("missing HUD navigation")?;
    require([canvas.first_selected.target(), nav.select_on_up.target(), nav.select_on_down.target()] == [Some(button); 3],
        format!("{} HUD links outside its own instance", ids[0]))
}

pub(super) fn banner(editor: &mut Editor, id: u64, count: &str) -> Result {
    editor.select(id)?;
    let tree = editor.tree();
    let text = label(node(&tree, "PrefabOverridesBtn::lbl")?);
    require(text.contains(count), format!("{id} badge {text:?}, expected {count}"))?;
    if let Some(member) = find(&tree, "PrefabMemberRow::lbl") {
        let left = id < 200;
        if (100..=204).contains(&id) {
            let root = if left { "Instance_Left" } else { "Instance_Right" };
            require(label(member).contains(root), format!("{id} Inspector shows wrong instance root"))?;
        }
    }
    Ok(())
}

fn marker(editor: &mut Editor, key: &str, expected: bool) -> Result {
    let id = format!("RevertField_{key}");
    require(find(&editor.tree(), &id).is_some() == expected, format!("{id} presence should be {expected}"))
}

fn export(editor: &mut Editor, output: &Path, evolved: Option<&(SceneAsset, Frames)>) -> Result<(Value, SceneAsset, Frames)> {
    save(editor)?;
    let path = editor.path(DUAL);
    let bytes = fs::read(&path)?;
    editor.open(DUAL)?;
    editor.history_is(0, 0, false)?;
    let scene = editor.scene();
    materialized(&scene, Stage::Evolved)?;
    for ids in [LEFT, RIGHT] { binding(editor, ids)?; }
    let frames = pixels::capture(editor, Stage::Evolved)?;
    if let Some((t6_scene, t6_frames)) = evolved {
        require(&scene == t6_scene, "T7 reopened scene differs from T6")?;
        pixels::identical(&frames, t6_frames)?;
    }
    save(editor)?;
    require(fs::read(&path)? == bytes, "second Ctrl+S changed the RON bytes")?;
    editor.history_is(0, 0, false)?;
    let saved = load_scene_ron(&path)?;
    let binary = "DualInstances.mscene.bin";
    save_scene_bin(&output.join(binary), &saved)?;
    require(load_scene_bin(&output.join(binary))? == saved, "T7 RON and BIN differ after decoding")?;
    let mut captures = Vec::new();
    for (index, (frame, [width, height])) in frames.iter().zip(SIZES).enumerate() {
        let file = format!("editor_t7_{width}x{height}.png");
        frame.save(output.join(&file))?;
        captures.push(json!({"path": file, "width": width, "height": height, "format": "RGBA8",
            "rgba_blake3": blake3::hash(frame.as_raw()).to_hex().to_string(), "probes": pixels::probes(frame, index)}));
    }
    let mut instances = Vec::new();
    for ids in [LEFT, RIGHT] {
        let mut members = Vec::new();
        for id in ids {
            let entity = editor.entity(id)?;
            let row = record(&scene, id)?;
            members.push(json!({"entity_id": id, "source_state": format!("{:?}", editor.node(entity)?.source_state),
                "link": row.prefab_link, "name": row.name, "active": row.active, "parent_id": row.parent_id,
                "translation": row.translation, "rotation": row.rotation, "scale": row.scale,
                "sprite": row.sprite, "ui_canvas": row.ui_canvas, "ui_image": row.ui_image,
                "ui_button": row.ui_button, "ui_navigation": row.ui_navigation}));
        }
        instances.push(json!({"instance_root_id": ids[0], "members": members}));
    }
    let receipt = json!({"scene_bin": binary, "scene_bin_blake3": blake3::hash(&fs::read(output.join(binary))?).to_hex().to_string(),
        "scene_ron": format!("project/{}/{DUAL}", super::FIXTURE), "history": editor.history_receipt(), "instances": instances, "captures": captures});
    Ok((receipt, scene, frames))
}

fn save(editor: &mut Editor) -> Result {
    let saves = |editor: &Editor| editor.state.console_logs.iter().filter(|entry| entry.message.starts_with("Saved scene -> ")).count();
    let before = saves(editor);
    editor.shortcut(KeyCode::KeyS);
    require(saves(editor) == before + 1 && !editor.state.scene_dirty, "Ctrl+S did not save the isolated scene")
}

fn unavailable(editor: &mut Editor, report: &mut Report, scene: &SceneAsset, frames: &Frames) -> Result {
    let path = editor.path(BANNER);
    let legal = fs::read(&path)?;
    let live: Vec<_> = LEFT.into_iter().chain(RIGHT).map(|id| editor.entity(id).map(|entity| (id, entity))).collect::<Result<_>>()?;
    let _ = report.check(&["T8a"], || {
        fs::remove_file(&path)?;
        outage(editor, &live, scene, frames, false)
    });
    let _ = report.check(&["T8b"], || {
        fs::write(&path, "(schema_version: 17, entities: [")?;
        outage(editor, &live, scene, frames, true)
    });
    report.check(&["T8c"], || {
        fs::write(&path, legal)?;
        editor.select(201)?;
        editor.click("PrefabRescanSourceBtn")?;
        for &(id, entity) in &live {
            require(editor.entity(id)? == entity && matches!(editor.node(entity)?.source_state, PrefabSourceState::Resolved { .. }),
                format!("{id} did not resolve in place"))?;
        }
        banner(editor, 201, "Overrides (2)")?;
        marker(editor, COLOR, true)?;
        editor.history_is(0, 0, false)?;
        require(&editor.scene() == scene, "restoring source changed T7 scene")?;
        pixels::identical(&pixels::capture(editor, Stage::Evolved)?, frames)
    })
}

fn outage(editor: &mut Editor, live: &[(u64, Entity)], scene: &SceneAsset, frames: &Frames, corrupt: bool) -> Result {
    let warnings = |editor: &Editor| editor.state.console_logs.iter().filter(|entry| entry.level == "WARN" && entry.message.contains("BannerUnit.prefab.ron")).count();
    let before = warnings(editor);
    editor.state.reload_prefab_sources(&mut editor.app);
    for &(id, entity) in live {
        require(editor.entity(id)? == entity, format!("{id} replaced during outage"))?;
        let state = &editor.node(entity)?.source_state;
        let ok = if corrupt { matches!(state, PrefabSourceState::InvalidAsset { .. }) } else { matches!(state, PrefabSourceState::MissingAsset) };
        require(ok, format!("{id} source status {state:?}"))?;
    }
    banner(editor, 201, "Stored (2)")?;
    let tree = editor.tree();
    for &(id, entity) in live {
        let root = editor.node(entity)?.instance_root == entity;
        let expected = if !root { pk::PREFAB_BLUE } else if corrupt { pk::ERR } else { pk::WARN };
        require(node(&tree, &format!("EntityRow_{}::ic", entity.to_bits()))?.style.text_color == expected, format!("Hierarchy {id} has the wrong source status tint"))?;
    }
    require(label(node(&tree, "PrefabSourceRow::lbl")?).contains(if corrupt { "Corrupt Prefab" } else { "Missing Prefab" }), "wrong source banner")?;
    node(&tree, "PrefabUnpackBtn")?;
    node(&tree, "PrefabRescanSourceBtn")?;
    require(find(&tree, "PrefabRevertAllBtn").is_none(), "Revert All available during outage")?;
    editor.click("PrefabOverridesBtn")?;
    let tree = editor.tree();
    for id in ["PrefabPopupRevertAllBtn", "PrefabPopupApplyAllBtn"] {
        require(!editor.state.prefab_ui.tab_order.borrow().iter().any(|control| control == id), format!("{id} focusable during outage"))?;
        if let Some(control) = find(&tree, &format!("{id}::lbl")) {
            require(control.style.text_color == pk::MUTED, format!("{id} enabled during outage"))?;
        }
    }
    editor.key(KeyCode::Escape);
    editor.click("PrefabRescanSourceBtn")?;
    editor.history_is(0, 0, false)?;
    require(&editor.scene() == scene, "source outage changed materialized records or coverage keys")?;
    pixels::identical(&pixels::capture(editor, Stage::Evolved)?, frames)?;
    require(warnings(editor) == before + 1, format!("expected one deduplicated Prefab warning, got {}", warnings(editor).saturating_sub(before)))
}

pub(super) fn legacy(editor: &mut Editor, report: &mut Report) -> Result {
    let path = editor.path(LEGACY);
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let bytes = [fs::read(&path)?, fs::read(&meta)?];
    editor.open(LEGACY_SCENE)?;
    let _ = report.check(&["T9a"], || {
        let scene = editor.scene();
        for id in 400..=403 {
            let entity = editor.entity(id)?;
            require(matches!(editor.node(entity)?.source_state, PrefabSourceState::Resolved { source_schema_version: 4, .. }), "legacy source did not resolve as v4")?;
            keys(record(&scene, id)?, &[])?;
        }
        let button = record(&scene, 403)?.ui_button.as_ref().ok_or("legacy button missing")?;
        require(button.focused_color == GREEN, "v4 focused color migration did not inherit green")?;
        banner(editor, 403, "Overrides (0)")?;
        node(&editor.tree(), "InspPrefabBanner::upgraded")?;
        editor.click("PrefabOverridesBtn")?;
        require(editor.tree().iter().any(|(_, widget)| label(widget).contains("No property overrides")), "legacy popup shows false differences")?;
        editor.key(KeyCode::Escape);
        editor.history_is(0, 0, false)?;
        require([fs::read(&path)?, fs::read(&meta)?] == bytes, "legacy source or sidecar changed when opened")
    });
    report.check(&["T9b"], || {
        let before = editor.app.world.query::<&me_scene::PrefabInstanceNode>().iter(&editor.app.world).count();
        editor.drop_asset_in_scene(&path, me_base::Vec3::new(2.0, 0.0, 0.0))?;
        require([fs::read(&path)?, fs::read(&meta)?] == bytes, "legacy source or sidecar changed when dragged into Scene")?;
        let scene = editor.scene();
        let ids: Vec<_> = scene.entities.iter().filter(|row| row.prefab_link.as_ref().is_some_and(|link| link.instance_root_id != 400)).map(|row| row.stable_id).collect();
        require(ids.len() == 4, format!("Project → Scene drag did not create four linked members (previously {before} linked, found new IDs {ids:?})"))?;
        require((500..=503).all(|id| ids.contains(&id)), format!("T9b expected IDs 500..503, got {ids:?}"))?;
        for (id, source) in (500..=503).zip(40..=43) {
            let entity = editor.entity(id)?;
            let link = editor.node(entity)?;
            require(link.instance_root_id == 500 && link.source_entity_id == source && matches!(link.source_state, PrefabSourceState::Resolved { source_schema_version: 4, .. }),
                format!("T9b incorrect source linkage for {id}: {link:?}"))?;
            keys(record(&scene, id)?, &[])?;
        }
        let placement = record(&scene, 500)?.translation;
        require(me_base::Vec3::from_array(placement).abs_diff_eq(me_base::Vec3::new(2.0, 0.0, 0.0), 1e-5), format!("T9b incorrect Scene placement {placement:?}"))?;
        require(record(&scene, 503)?.ui_button.as_ref().is_some_and(|button| button.focused_color == GREEN), "new v4 instance lost the migrated focus color")?;
        banner(editor, 500, "Overrides (0)")?;
        editor.field("Fold_Transform", "Scrub_Pos_X")?;
        require(editor.tree().iter().any(|(_, widget)| widget.name.ends_with("::placement_pin")), "new v4 instance lacks the placement pin")?;
        editor.history_is(1, 0, true)
    })
}
