use super::{BANNER, DUAL, Editor, FIXTURE, LEFT, LEGACY_SCENE, RIGHT, Report, Result, require, write_prefab};
use super::editor::{find, node};
use super::walkthrough::{keys, record};
use crate::inspector_image_fill_actions::{CLOCKWISE, METHOD, NUMBER, ORIGIN};
use me_asset::{AssetMeta, ImporterKind};
use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_scene::{PrefabAsset, PrefabSourceRef, SceneAsset, SceneOp, TransactionBatch, UiImage};
use me_scene::format::{load_scene_ron, save_scene_ron};
use std::fs;
use winit::{event::MouseButton, keyboard::KeyCode};

const SCENE: &str = "scenes/CanvasFillInstances.mscene.ron";
const SOURCE: &str = "Prefabs/CanvasFillUnit.prefab.ron";
const PROPERTIES: [(&str, &str); 4] = [
    ("ui_image.fill.method", METHOD), ("ui_image.fill.origin", ORIGIN),
    ("ui_image.fill.amount", NUMBER), ("ui_image.fill.clockwise", CLOCKWISE),
];
const INITIAL: ImageFillConfig = ImageFillConfig { method: ImageFillMethod::Radial360, origin: 0, amount: 0.875, clockwise: true };
const EVOLVED: ImageFillConfig = ImageFillConfig { method: ImageFillMethod::Radial90, origin: 0, amount: 0.75, clockwise: true };
const EDITED: ImageFillConfig = ImageFillConfig { method: ImageFillMethod::Radial180, origin: 2, amount: 0.35, clockwise: false };

pub(super) fn verify(editor: &mut Editor, report: &mut Report) -> Result {
    let result = (|| {
        editor.layout([1600, 900], 360.0);
        report.check(&["CIFU-11.compat"], || {
            let scene = load_scene_ron(&editor.path(LEGACY_SCENE))?;
            let image = record(&scene, 403)?.ui_image.as_ref().ok_or("legacy UiImage missing")?;
            require(image.fill == ImageFillConfig::default(), "omitted legacy fill did not default")?;
            let path = editor.path("scenes/LegacyFillRoundTrip.mscene.ron");
            save_scene_ron(&path, &scene)?;
            require(!fs::read_to_string(path)?.lines().any(|line| line.trim_start().starts_with("fill:")), "default legacy fill was serialized")
        })?;
        let mut source = fixture(editor)?;
        editor.open(SCENE)?;
        editor.select(104)?;
        editor.field("Fold_UiImage", NUMBER)?;
        editor.number(NUMBER, "0.35")?;
        fills(editor, ImageFillConfig { amount: 0.35, ..INITIAL }, INITIAL, &[PROPERTIES[2].0])?;
        let mut ui_ok = report.check(&["CIFU-11.marker_amount"], || markers(editor, &[PROPERTIES[2].0])).is_ok();
        editor.history_is(1, 0, true)?;

        report.check(&["CIFU-11.propagation"], || {
            source_image(&mut source)?.fill = EVOLVED;
            write_prefab(&editor.path(SOURCE), &source)?;
            editor.state.reload_prefab_sources(&mut editor.app);
            fills(editor, ImageFillConfig { amount: 0.35, ..EVOLVED }, EVOLVED, &[PROPERTIES[2].0])?;
            editor.history_is(1, 0, true)
        })?;
        pick(editor, METHOD, 3)?;
        pick(editor, ORIGIN, 2)?;
        editor.click(CLOCKWISE)?;
        let all = ["ui_image.fill.amount", "ui_image.fill.clockwise", "ui_image.fill.method", "ui_image.fill.origin"];
        fills(editor, EDITED, EVOLVED, &all)?;
        ui_ok &= report.check(&["CIFU-11.markers_all"], || markers(editor, &all)).is_ok();
        editor.history_is(4, 0, true)?;

        for (index, (key, control)) in PROPERTIES.into_iter().enumerate() {
            let menu = format!("{key}.menu");
            let action = report.check(&[&menu], || {
                editor.mouse(control, MouseButton::Right)?;
                editor.click("FieldCtx_RevertField")?;
                editor.history_is(5, 0, true)
            });
            ui_ok &= action.is_ok();
            if action.is_err() {
                editor.state.close_menus();
                let owner = editor.entity(104)?;
                commit(editor, SceneOp::RevertPrefabField { entity_bits: owner.to_bits(), field_key: key.into() })?;
            }
            report.check(&[key], || {
                let mut expected = EDITED;
                match index {
                    0 => expected.method = EVOLVED.method,
                    1 => expected.origin = EVOLVED.origin,
                    2 => expected.amount = EVOLVED.amount,
                    _ => expected.clockwise = EVOLVED.clockwise,
                }
                let remaining: Vec<_> = all.into_iter().filter(|&value| value != key).collect();
                fills(editor, expected, EVOLVED, &remaining)?;
                editor.history_is(5, 0, true)?;
                editor.shortcut(KeyCode::KeyZ);
                fills(editor, EDITED, EVOLVED, &all)?;
                editor.history_is(4, 1, true)?;
                editor.shortcut(KeyCode::KeyY);
                fills(editor, expected, EVOLVED, &remaining)?;
                editor.history_is(5, 0, true)?;
                editor.shortcut(KeyCode::KeyZ);
                fills(editor, EDITED, EVOLVED, &all)?;
                editor.history_is(4, 1, true)
            })?;
        }

        let menu = report.check(&["CIFU-11.component_menu"], || {
            editor.click("CompMenu_UiImage")?;
            editor.click("CompCtx_RevertComp")?;
            editor.history_is(5, 0, true)
        });
        ui_ok &= menu.is_ok();
        if menu.is_err() {
            editor.state.close_menus();
            let owner = editor.entity(104)?;
            commit(editor, SceneOp::RevertPrefabComponent { entity_bits: owner.to_bits(), component_key: "ui_image".into() })?;
        }
        report.check(&["CIFU-11.component"], || {
            fills(editor, EVOLVED, EVOLVED, &[])?;
            editor.history_is(5, 0, true)?;
            editor.shortcut(KeyCode::KeyZ);
            fills(editor, EDITED, EVOLVED, &all)?;
            editor.history_is(4, 1, true)
        })?;
        report.check(&["CIFU-11.play_stop"], || play(editor, &all))?;
        require(ui_ok, "one or more Canvas Inspector marker or menu checks failed")
    })();
    report.check(&["CIFU-11"], || result)
}

fn commit(editor: &mut Editor, operation: SceneOp) -> Result {
    require(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Verify Canvas Prefab restore".into(), ops: vec![operation] }).is_some(),
        "Canvas Prefab restore transaction failed")
}

fn pick(editor: &mut Editor, id: &str, index: u8) -> Result {
    editor.click(id)?;
    editor.click(&format!("CanvasPick_{id}_{index}"))
}

fn fixture(editor: &mut Editor) -> Result<PrefabAsset> {
    let mut source: PrefabAsset = ron::from_str(&fs::read_to_string(editor.path(BANNER))?)?;
    let image = source_image(&mut source)?;
    image.draw_mode = SpriteDrawMode::Filled;
    image.fill = INITIAL;
    let source_path = format!("{FIXTURE}/{SOURCE}");
    let meta = AssetMeta::for_path(&source_path, ImporterKind::Prefab);
    let path = editor.path(SOURCE);
    write_prefab(&path, &source)?;
    meta.write(&path)?;
    let mut scene: SceneAsset = load_scene_ron(&editor.path(DUAL))?;
    scene.name = "CanvasFillInstances".into();
    for row in &mut scene.entities {
        if let Some(link) = &mut row.prefab_link {
            link.source = PrefabSourceRef { guid: Some(meta.guid), path: source_path.clone() };
            if link.source_entity_id == 14 { row.ui_image = Some(source_image(&mut source)?.clone()); }
        }
    }
    save_scene_ron(&editor.path(SCENE), &scene)?;
    Ok(source)
}

fn source_image(source: &mut PrefabAsset) -> Result<&mut UiImage> {
    source.entities.iter_mut().find(|record| record.stable_id == 14).and_then(|row| row.ui_image.as_mut()).ok_or_else(|| "source 14 has no UiImage".into())
}

fn fills(editor: &mut Editor, left: ImageFillConfig, right: ImageFillConfig, left_keys: &[&str]) -> Result {
    let scene = editor.scene();
    for (id, expected, fields) in [(LEFT[4], left, left_keys), (RIGHT[4], right, &[][..])] {
        let row = record(&scene, id)?;
        keys(row, fields)?;
        let fill = row.ui_image.as_ref().ok_or("fixture ActionBtn lost UiImage")?.fill;
        require(fill == expected, format!("ActionBtn {id} fill {fill:?}, expected {expected:?}"))?;
    }
    Ok(())
}

fn markers(editor: &mut Editor, keys: &[&str]) -> Result {
    let tree = editor.tree();
    for (key, _) in PROPERTIES {
        let id = format!("RevertField_{key}");
        require(find(&tree, &id).is_some() == keys.contains(&key), format!("unexpected state of {id}"))?;
    }
    Ok(())
}

fn play(editor: &mut Editor, all: &[&str]) -> Result {
    use me_anim::anim2d::{AnimationClip2D, ClipRef, Track2D, TrackProperty2D, TrackValue2D};
    use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
    use me_script::{ScriptComponents, ScriptSlot};

    let script = format!("{FIXTURE}/Prefabs/verify_prefab_fill.js");
    let clip = format!("{FIXTURE}/Prefabs/verify_prefab_fill.anim2d.ron");
    let script_path = editor.state.project_root.join(&script);
    let clip_path = editor.state.project_root.join(&clip);
    let script_meta = AssetMeta::for_path(&script, ImporterKind::Script);
    let clip_meta = AssetMeta::for_path(&clip, ImporterKind::Animation2DClip);
    fs::write(&script_path, r#"export default { onUpdate(ctx) { ctx.setImageFill({method: "Horizontal", origin: 1, amount: 0.25, clockwise: false}); } };"#)?;
    script_meta.write(&script_path)?;
    let mut kind = TrackProperty2D::ImageFillAmount.empty_kind();
    require(kind.upsert_key(0, TrackValue2D::ImageFillAmount(0.125)), "animation test key rejected")?;
    let data = AnimationClip2D { tracks: vec![Track2D { slot: 0, kind }], ..Default::default() };
    fs::write(&clip_path, data.to_ron()?)?;
    clip_meta.write(&clip_path)?;

    let left = editor.entity(104)?;
    let right = editor.entity(204)?;
    editor.app.world.entity_mut(left).insert(ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, script_guid: Some(script_meta.guid), script_path: script, ..Default::default()
    }], 2));
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(ClipRef { guid: clip_meta.guid, path: clip });
    editor.app.world.entity_mut(right).insert(player);
    editor.state.refresh_assets();

    let before = editor.scene();
    let history = editor.history_receipt();
    let size = super::pixels::SIZES[0];
    let frame = editor.capture(size)?;
    editor.click("PlayButton")?;
    require(editor.state.is_playing, "Play did not start Canvas runtime")?;
    editor.app.tick(1.0 / 60.0);
    let left = editor.entity(104)?;
    let right = editor.entity(204)?;
    let script_fill = editor.app.world.get::<UiImage>(left).ok_or("script target lost UiImage")?.fill;
    require(script_fill == ImageFillConfig { method: ImageFillMethod::Horizontal, origin: 1, amount: 0.25, clockwise: false }, "QuickJS fill did not update all four runtime fields")?;
    require(editor.app.world.get::<UiImage>(right).is_some_and(|image| image.fill.amount == 0.125), "animation did not update the right instance runtime fill")?;
    node(&editor.tree(), "InspPrefabBanner::play")?;
    editor.click("PlayButton")?;
    require(!editor.state.is_playing, "Stop did not exit Canvas runtime")?;
    fills(editor, EDITED, EVOLVED, all)?;
    require(editor.scene() == before && editor.history_receipt() == history, "Stop did not restore Canvas scene, dirty flag and history labels")?;
    require(editor.capture(size)? == frame, "Canvas RGBA changed after Stop")?;
    for path in [script_path, clip_path] {
        fs::remove_file(AssetMeta::sidecar_path(&path))?;
        fs::remove_file(path)?;
    }
    Ok(())
}
