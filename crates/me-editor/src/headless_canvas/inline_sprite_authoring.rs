//! Replays the 200 px Inline Sprite Inspector with the production Editor controller.

mod replay;

use super::{Verification, VerifyResult, copy_fixture};
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{InlineSpriteRef, is_valid_inline_sprite_key};
use replay::{Replay, expect};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::keyboard::KeyCode;

const FLAG: &str = "--verify-inline-sprite-inspector";
const PACK: &str = "assets/canvas-text-inline-sprites";
const SCENE: &str = "assets/scenes/InlineMixed.mscene.ron";
const SPRITE: &str = "assets/Sprites/Geometry.png";
const TARGET: &str = "ProbeText";
const WINDOW: [u32; 2] = [880, 640];
const WIDTH: f32 = 200.0;
const REPORT: &str = "inline-sprite-inspector.json";
const TOGGLE: &str = "InlineSpriteToggle";
const INSERT: &str = "InlineSpriteInsert";
const LOCATE: &str = "InlineSpriteLocate_0";
const REBIND: &str = "InlineSpriteRebind_0";
const CLEAR: &str = "InlineSpriteClear_0";
const EDIT_WIDTH: &str = "CanvasEdit_InlineSpriteWidth_0";
const EDIT_HEIGHT: &str = "CanvasEdit_InlineSpriteHeight_0";
const EDIT_ALT: &str = "CanvasEdit_InlineSpriteAlt_0";
const CONTROLS: [&str; 8] = [TOGGLE, INSERT, LOCATE, REBIND, CLEAR, EDIT_WIDTH, EDIT_HEIGHT, EDIT_ALT];

pub(super) fn run(args: &[String], index: usize) -> bool {
    let result = (|| -> VerifyResult {
        expect(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing output directory")?.to_owned();
        let worker = std::thread::Builder::new().name("inline-sprite-inspector".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|err| err.to_string()))?;
        worker.join().map_err(|_| "inline Sprite Inspector worker panicked")??;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Inline Sprite Inspector: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(output: &Path) -> VerifyResult {
    let fixture = Path::new(PACK).canonicalize()?;
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    expect(!output.starts_with(&fixture), "output must be outside the shared fixture")?;
    let project = output.join("project");
    let mut report = Report { phase: "fixture", checks: Vec::new(), hits: Vec::new() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        fs::create_dir(&project)?;
        copy_fixture(&fixture, &project)?;
        verify_project(&project, &mut report)
    })).unwrap_or_else(|panic| {
        let reason = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked");
        Err(reason.to_owned().into())
    });
    let error = result.as_ref().err().map(|error| error.to_string());
    let receipt = json!({ "schema_version": 1, "fixture": PACK, "scene": SCENE, "target": TARGET, "output_project": "project",
        "window_px": WINDOW, "expected_inspector_px": WIDTH, "exit_code": u8::from(error.is_some()), "phase": report.phase,
        "error": error, "checkpoints": report.checks, "center_hits": report.hits });
    fs::write(output.join(REPORT), serde_json::to_vec_pretty(&receipt)?)?;
    println!("Inline Sprite Inspector: {} checkpoints, {} center hits; {}", report.checks.len(), report.hits.len(), output.join(REPORT).display());
    result.map_err(|error| format!("{}: {error}", report.phase).into())
}

struct Report {
    phase: &'static str,
    checks: Vec<Value>,
    hits: Vec<Value>,
}

fn verify_project(project: &Path, report: &mut Report) -> VerifyResult {
    let geometry = project.join(SPRITE);
    let mut meta = AssetMeta::read(&geometry, SPRITE, ImporterKind::Sprite)?;
    let reference = |slice_id| InlineSpriteRef { guid: Some(meta.guid), path: SPRITE.into(), slice_id };
    let (coin, neighbor) = (reference(1), reference(2));
    expect(meta.sprite.slices.iter().map(|slice| slice.id).eq([1, 2]), "fixture slice IDs changed")?;
    let mut editor = Verification::with_dimensions(project, WINDOW)?;
    editor.state.open_scene_document(&project.join(SCENE), &mut editor.app)?;
    let mut replay = Replay::new(editor, report);
    replay.phase("layout");
    replay.select()?;
    replay.check_width()?;
    let original = replay.read()?;
    expect(original.inline_sprites_enabled && original.inline_sprite_bindings.len() == 1 && original.inline_sprite_bindings[0].sprite == coin, "fixture needs its enabled coin binding")?;

    replay.phase("locate_and_toggle");
    let history = replay.history();
    replay.click(LOCATE)?;
    replay.verify_location(&geometry, coin.slice_id)?;
    replay.unchanged(&original, history)?;
    replay.select()?;
    let mut disabled = original.clone();
    disabled.inline_sprites_enabled = false;
    replay.one_edit(&disabled, |replay| replay.click(TOGGLE))?;
    replay.one_edit(&original, |replay| replay.click(TOGGLE))?;
    replay.checkpoint("locate_and_toggle", json!({"located_slice": coin.slice_id, "enabled": true}));

    replay.phase("insert");
    let history = replay.history();
    replay.click(INSERT)?;
    replay.unchanged(&original, history)?;
    replay.choose(&geometry, coin.slice_id, "Coin")?;
    let inserted = replay.read()?;
    expect(inserted.inline_sprite_bindings.len() == 2 && inserted.inline_sprite_bindings[0] == original.inline_sprite_bindings[0], "insertion must preserve the existing binding")?;
    let binding = &inserted.inline_sprite_bindings[1];
    expect(is_valid_inline_sprite_key(&binding.key) && binding.key != "coin" && binding.sprite == coin && binding.width_em == 1.0 && binding.height_em == 1.0,
        "inserted binding has wrong key, slice identity or default dimensions")?;
    let marker = format!("<sprite={}>", binding.key);
    let mut retained = inserted.clone();
    retained.inline_sprite_bindings.pop();
    retained.text = retained.text.replace(&marker, "").trim_end().into();
    expect(inserted.text.matches(&marker).count() == 1 && retained == original, "insertion must add one marker and binding while preserving the remaining UiText")?;
    replay.verify_one_edit(&original, history, &inserted)?;
    replay.checkpoint("insert_undo_redo", json!({"marker": marker, "binding_index": 1}));

    replay.phase("fields");
    let mut fields = inserted.clone();
    fields.inline_sprite_bindings[0].width_em = 1.5;
    replay.one_edit(&fields, |replay| replay.field(EDIT_WIDTH, "1.5"))?;
    fields.inline_sprite_bindings[0].height_em = 1.25;
    replay.one_edit(&fields, |replay| replay.field(EDIT_HEIGHT, "1.25"))?;
    fields.inline_sprite_bindings[0].alt = "金币奖励".into();
    replay.one_edit(&fields, |replay| replay.field(EDIT_ALT, "金币奖励"))?;
    replay.checkpoint("width_height_alt_undo_redo", json!({"width_em": 1.5, "height_em": 1.25, "alt": "金币奖励"}));

    replay.phase("zero_transactions");
    replay.undo();
    let undone = replay.read()?;
    let history = replay.history();
    expect(history.redo == 1 && undone.inline_sprite_bindings[0].alt == original.inline_sprite_bindings[0].alt, "invalid input check requires pending alt redo")?;
    let too_long = "金".repeat(86);
    for (field, value) in [(EDIT_WIDTH, "NaN"), (EDIT_HEIGHT, "4.01"), (EDIT_ALT, too_long.as_str()),
        (EDIT_WIDTH, "1.5"), (EDIT_HEIGHT, "1.25"), (EDIT_ALT, undone.inline_sprite_bindings[0].alt.as_str())] {
        replay.field(field, value)?;
        replay.unchanged(&undone, history)?;
        replay.key(KeyCode::Escape, false);
    }
    replay.redo();
    expect(replay.read()? == fields, "zero-transaction attempts changed the existing redo")?;
    replay.checkpoint("invalid_and_equal_values", json!({"attempts": 6, "transactions": 0, "redo_preserved": true}));

    replay.phase("missing_slice");
    replay.sample(&coin, false)?;
    let history = replay.history();
    meta.sprite.slices.retain(|slice| slice.id != coin.slice_id);
    meta.write(&geometry)?;
    replay.refresh_assets();
    replay.sample(&coin, true)?;
    replay.missing_label()?;
    replay.click(LOCATE)?;
    replay.verify_location(&geometry, 0)?;
    replay.unchanged(&fields, history)?;
    replay.select()?;
    replay.checkpoint("missing_preserves_identity", json!({"reference": coin, "mutation": "slice 1 removed from isolated Geometry.png.meta", "located_owner": true}));

    replay.phase("rebind_and_clear");
    let mut rebound = fields.clone();
    rebound.inline_sprite_bindings[0].sprite = neighbor.clone();
    replay.one_edit(&rebound, |replay| {
        replay.click(REBIND)?;
        replay.choose(&geometry, neighbor.slice_id, "UnusedNeighbor")
    })?;
    replay.sample(&neighbor, false)?;
    let history = replay.history();
    replay.click(REBIND)?;
    replay.choose(&geometry, neighbor.slice_id, "UnusedNeighbor")?;
    replay.unchanged(&rebound, history)?;
    let mut cleared = rebound.clone();
    cleared.inline_sprite_bindings[0].sprite = InlineSpriteRef::default();
    replay.one_edit(&cleared, |replay| replay.click(CLEAR))?;
    replay.checkpoint("rebind_and_clear_undo_redo", json!({"rebound": neighbor, "cleared_reference": cleared.inline_sprite_bindings[0].sprite, "same_slice_transactions": 0}));

    replay.phase("play_stop");
    replay.undo();
    expect(replay.read()? == rebound, "clear undo did not restore the binding before Play")?;
    replay.play_stop(&rebound)?;
    replay.checkpoint("play_read_only_stop_restores", json!({"controls": CONTROLS, "history_preserved": true, "runtime_change_restored": true}));
    replay.phase("complete");
    Ok(())
}
