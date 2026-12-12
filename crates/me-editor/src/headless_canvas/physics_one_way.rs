mod authoring;
mod trace;

use super::{Verification, VerifyResult, copy_fixture};
use crate::state::EditorLayout;
use me_app::Time;
use me_physics::{OneWayPlatform2D, PhysicsWorld2D};
use me_scene::{TransactionLog, capture_scene_snapshot, scene_record_id};
use serde_json::{Value, json};
use std::{fs, path::Path};

const PACK: &str = "assets/physics-2d-one-way";
const GYM: &str = "assets/physics-2d-one-way/one_way_gym.mscene.ron";
const LEGACY: &str = "assets/physics-2d-one-way/legacy_two_way_ref.mscene.ron";
const ARCHIVE: &str = "legacy-v11.mscene.bin";
const GYM_STEPS: u32 = 320;
const CONTROL_STEPS: u32 = 90;

pub(super) fn run(args: &[String], index: usize) -> bool {
    let result = (|| -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("one-way verification requires --nographics".into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("one-way verification requires an output directory")?.clone();
        let job = std::thread::Builder::new().name("one-way-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|err| err.to_string()))?;
        job.join().map_err(|_| "one-way verification worker panicked")??;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Physics 2D one-way: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    fs::create_dir(&project)?;
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    for dependency in ["assets/tilemap-grid/Tiles/Red.tile.ron", "assets/tilemap-grid/Textures/Swatches.png"] {
        let target = project.join(dependency);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(dependency, &target)?;
        fs::copy(format!("{dependency}.meta"), me_asset::AssetMeta::sidecar_path(&target))?;
    }
    let archive = fs::read("crates/me-scene/tests/fixtures/canvas-navigation-v11.bin")?;
    assert!(archive.starts_with(b"MSCENE11"));
    fs::write(project.join(ARCHIVE), archive)?;
    // The frozen Canvas fixture contains a disabled slot. Player still validates its asset GUID.
    let disabled_script = project.join("assets/legacy-reference/canvas.js");
    fs::create_dir_all(disabled_script.parent().unwrap())?;
    fs::write(&disabled_script, "export default {};\n")?;
    fs::write(me_asset::AssetMeta::sidecar_path(&disabled_script),
        "(schema_version: 2, guid: ((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)), importer: Script)\n")?;

    let mut editor = Verification::with_dimensions(&project, [1600, 900])?;
    me_scene::tilemap_physics::set_tilemap_physics_project(&mut editor.app.world, &project, 0);
    trace::install(&mut editor.app);
    let mut rows = Vec::new();
    let checks: [(&str, &str, fn(&mut Verification) -> VerifyResult); 7] = [
        ("OW-01", "UI nodes, hit pass-through and zero corner radius", authoring::nodes),
        ("OW-02", "creation, attachment, collider fix, duplicate and undo/redo", authoring::creation),
        ("OW-03", "direction presets, invalid edits and raw RON diagnostics", authoring::fields),
        ("OW-04", "sensor warning, deduplication, solid conversion and undo", authoring::sensor),
        ("OW-05", "arrow vectors, disabled styling and viewport isolation", authoring::gizmo),
        ("OW-06", "continuous pointer drag, Esc, undo and redo", authoring::drag),
        ("OW-07", "200 px bounds, layout and keyboard focus", authoring::narrow),
    ];
    for (id, scope, check) in checks {
        record(&mut rows, id, scope, || {
            open(&mut editor, GYM)?;
            check(&mut editor)
        });
    }
    for (id, scope) in [
        ("OW-08", "S1/S2/S4: gym-editor.json and cross-host truth"),
        ("OW-09", "S3: gym-editor.json and cross-host truth"),
        ("OW-10", "S5/S6: gym-editor.json and cross-host truth"),
    ] {
        rows.push(json!({ "id": id, "status": "pending_comparison", "scope": scope }));
    }
    record(&mut rows, "OW-11", "legacy RON real fixed-step replay and frozen MSCENE11 read/play", || {
        open(&mut editor, LEGACY)?;
        assert!(!editor.state.scene_dirty);
        assert!(editor.app.world.query::<&OneWayPlatform2D>().iter(&editor.app.world).next().is_none());
        run_steps(&mut editor, CONTROL_STEPS, &output.join("legacy-editor.json"))?;

        let scene = me_scene::load_scene_bin(&project.join(ARCHIVE))?;
        assert_eq!(scene.name, "Legacy focus defaults");
        assert!(scene.entities.iter().any(|entity| entity.stable_id == 200 && !entity.scripts.is_empty()));
        me_scene::restore_scene_snapshot(&mut editor.app.world, &scene);
        assert!(editor.app.world.query::<&OneWayPlatform2D>().iter(&editor.app.world).next().is_none());
        editor.app.tick_edit_only();
        run_steps(&mut editor, CONTROL_STEPS, &output.join("archive-editor.json"))
    });
    record(&mut rows, "OW-12", "Save/reopen and clean/pre-dirty Play/Pause/Step/Stop", || {
        open(&mut editor, GYM)?;
        run_steps(&mut editor, GYM_STEPS, &output.join("gym-editor.json"))?;
        authoring::save_reopen(&mut editor)?;
        authoring::dirty_play(&mut editor)
    });
    let desktop = [
        ("DESK-OW-01", "physical down+jump and repeated drops"),
        ("DESK-OW-02", "live pointer slider and native Scene rotate gizmo"),
        ("DESK-OW-03", "moving a native window across mixed-DPI monitors"),
    ].map(|(id, scope)| json!({ "id": id, "status": "pending_desktop", "scope": scope }));
    fs::write(output.join("editor-ow.json"), serde_json::to_vec_pretty(&json!({
        "checks": rows, "desktop": desktop,
        "pending_comparison": ["OW-08", "OW-09", "OW-10", "OW-11", "OW-12"],
        "static_gates": ["python scripts/check-arch.py", "npm run check:asset-meta"],
    }))?)?;
    if rows.iter().any(|row| row["status"] == "fail") { return Err("see editor-ow.json for failed checks".into()); }
    Ok(())
}

fn record(rows: &mut Vec<Value>, id: &str, scope: &str, check: impl FnOnce() -> VerifyResult) {
    let message = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        Ok(result) => result.err().map(|err| err.to_string()),
        Err(err) => Some(err.downcast_ref::<String>().map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked").into()),
    };
    let status = if message.is_none() { "pass" } else { "fail" };
    println!("{id} {status}: {scope}");
    rows.push(json!({ "id": id, "scope": scope, "status": status, "error": message }));
}

fn open(editor: &mut Verification, path: &str) -> VerifyResult {
    editor.state.inspector_locked = false;
    editor.state.locked_entity = None;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.open_scene_document(Path::new(path), &mut editor.app)?;
    Ok(())
}

fn history(editor: &Verification) -> [usize; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}

fn stable_selection(editor: &Verification) -> Option<u64> {
    editor.state.selected.and_then(|entity| scene_record_id(&editor.app.world, entity))
}

fn run_steps(editor: &mut Verification, length: u32, out: &Path) -> VerifyResult {
    let before = capture_scene_snapshot(&mut editor.app.world, "one-way edit snapshot");
    let saved = (stable_selection(editor), editor.state.scene_dirty, history(editor));
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.toggle_pause();
    assert!(editor.state.is_playing && editor.state.is_paused);
    assert_eq!(editor.app.world.resource::<Time>().frame_count, 0);
    trace::start(&mut editor.app);
    let is_gym = before.entities.iter().any(|entity| entity.name == "Actor_S5");
    let mut pulse_active = false;
    let mut telemetry = Vec::new();
    for step in 1..=length {
        if step == 1 { editor.click("StepButton"); } else { editor.state.step_play_frame(&mut editor.app); }
        assert_eq!(editor.app.world.resource::<Time>().frame_count, u64::from(step));
        if step == 151 && is_gym {
            let actor = editor.entity("Actor_S5");
            let deck = editor.entity("Deck_Flat");
            pulse_active = editor.app.world.resource::<PhysicsWorld2D>().is_one_way_pass_through_active(deck, actor);
        }
        if is_gym && length >= 183 && matches!(step, 151 | 183) {
            telemetry.push((step, authoring::drop_telemetry(editor, step == 151)));
        }
    }
    trace::write(&mut editor.app, out, length)?;
    editor.state.exit_play_mode(&mut editor.app);
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    assert!(!is_gym || length < 151 || pulse_active, "step 151 did not activate the S5 request");
    if !telemetry.is_empty() {
        fs::write(out.with_file_name("gym-editor-telemetry.json"), serde_json::to_vec(&telemetry)?)?;
        assert!(telemetry.iter().all(|&(_, matched)| matched), "drop-through Inspector or Scene indicators disagreed with fixed-step state");
    }
    assert_eq!(editor.app.world.resource::<PhysicsWorld2D>().one_way_pass_through_count(), 0);
    assert_eq!((stable_selection(editor), editor.state.scene_dirty, history(editor)), saved);
    assert!(capture_scene_snapshot(&mut editor.app.world, "one-way edit snapshot") == before, "edit snapshot changed across Play/Stop");
    Ok(())
}
