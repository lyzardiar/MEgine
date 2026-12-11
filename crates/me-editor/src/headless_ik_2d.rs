//! Fixed-step Game evidence and native authoring replay for Sprite IK.
use super::{Verification, VerifyResult, copy_fixture, skinning_2d};
use crate::state::GameAspect;
use me_ecs::{Entity, SceneRecordId};
use me_render::{RenderPipelineAsset, SpriteIk2D, sprite_ik::{IkFault2D, RuntimeIkTargetBinding, SpriteIkGeometry2D, SpriteIkReadout2D}};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog, scene_record_id};
use serde_json::{Value, json};
use std::{fs, path::Path};

const PACK: &str = "assets/sprite-ik-2d";
const SIZE: [u32; 2] = [320, 180];
#[path = "headless_ik_2d/replay.rs"]
mod replay;
#[path = "headless_ik_2d/archive.rs"]
mod archive;
const CASES: &[(&str, &[u64])] = &[
    ("K1_ReachCcw", &[0]), ("K1_ReachCw", &[0]), ("K1_ThreeJointFree", &[0]), ("K1_ThreeJointConstrained", &[0]),
    ("K2_OverReach", &[0, 15, 30]), ("K2_InnerFold", &[0]),
    ("K3_Weight00", &[0]), ("K3_Weight05", &[0, 15]), ("K3_Weight10", &[0]),
    ("K4_MirrorFlipX", &[0]), ("K4_MirrorNegScaleX", &[0]), ("K5_TargetLifecycle", &[15, 30]), ("K5_TargetMissing", &[30]),
];

pub(super) fn run_if_requested(args: &[String]) -> bool {
    if let Some(index) = args.iter().position(|arg| arg == "--verify-sprite-ik-archives") {
        let result = (|| -> VerifyResult {
            if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-sprite-ik-archives requires --nographics".into()); }
            let Some([output, project, manifest]) = args.get(index + 1..index + 4) else { return Err("usage: --verify-sprite-ik-archives <output.json> <project> <manifest.json>".into()); };
            let (output, project, manifest) = (output.clone(), project.clone(), manifest.clone());
            std::thread::Builder::new().name("verify-sprite-ik-archives".into()).stack_size(8 * 1024 * 1024)
                .spawn(move || archive::run(Path::new(&output), Path::new(&project), Path::new(&manifest)).map_err(|error| error.to_string()))?
                .join().map_err(|_| "Sprite IK archive verification panicked")??;
            Ok(())
        })();
        if let Err(error) = result { eprintln!("Sprite IK archive verification: {error}"); std::process::exit(1); }
        return true;
    }
    let Some(index) = args.iter().position(|arg| arg == "--verify-sprite-ik-2d") else { return false; };
    let run = || -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-sprite-ik-2d requires --nographics".into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing Sprite IK verification output directory")?.clone();
        std::thread::Builder::new().name("verify-sprite-ik-2d".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Sprite IK verification panicked")??;
        Ok(())
    };
    if let Err(error) = run() { eprintln!("Sprite IK 2D verification: {error}"); std::process::exit(1); }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join(format!("project-{}", std::process::id()));
    fs::create_dir(&project)?;
    let result = std::panic::catch_unwind(|| verify_project(&output, &project));
    let cleanup = fs::remove_dir_all(&project);
    if let Err(ref error) = cleanup { eprintln!("Sprite IK project cleanup failed: {error}"); }
    match result {
        Ok(result) => result?,
        Err(panic) => std::panic::resume_unwind(panic),
    }
    cleanup?;
    Ok(())
}

fn verify_project(output: &Path, project: &Path) -> VerifyResult {
    let source = std::env::current_dir()?.join(PACK);
    copy_fixture(&source, &project.join(PACK))?;
    me_asset::bake_sprite_atlases(project, false)?;
    let fixed = fixed_steps(output, project);
    let author = replay::run(output, project);
    fixed?;
    author
}

fn fixed_steps(output: &Path, project: &Path) -> VerifyResult {
    let mut editor = Verification::with_dimensions(project, [1024, 720])?;
    let mut samples = serde_json::Map::new();
    for &(case, frames) in CASES {
        editor.state.open_scene_document(&project.join(PACK).join(format!("scenes/{case}.mscene.ron")), &mut editor.app)?;
        editor.state.game_aspect = GameAspect::Free;
        editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        let host = find_host(&mut editor).ok_or("missing Sprite IK host")?;
        let host = if case == "K5_TargetLifecycle" { verify_reopen(&mut editor, host)? } else { host };
        editor.state.select_entity(Some(host), &editor.app);
        let initial_ik = capture_binding(&editor, host).ok_or("missing authored IK settings")?;
        let transforms = authored_transforms(&mut editor, host, &initial_ik);
        let dirty = editor.state.scene_dirty;
        let scene_history = history(&editor);
        let clip_dirty = editor.state.anim2d.dirty();
        let clip_drafts = clip_state(&editor);
        let preview = editor.state.anim2d.preview.map(|session| (session.guid, session.tick, session.playing));
        editor.state.enter_play_mode(&mut editor.app);
        if !editor.state.is_playing { return Err(format!("{case} failed to start Play").into()); }
        let mut current = 0;
        let mut removed = None;
        for &frame in frames {
            for _ in current..frame { editor.state.step_play_frame(&mut editor.app); }
            current = frame;
            if editor.state.play_step_count != frame { return Err(format!("{case} did not reach fixed step F{frame}").into()); }
            if case == "K5_TargetLifecycle" && frame == 30 {
                let host = find_host(&mut editor).ok_or("missing runtime IK host")?;
                let target = editor.app.world.get::<SpriteIk2D>(host).and_then(|ik| ik.solvers.first())
                    .and_then(|chain| chain.target.resolve_target(&editor.app.world)).ok_or("missing live K5 target")?;
                let id = scene_record_id(&editor.app.world, target).ok_or("missing K5 stable ID")?;
                editor.state.commit_tx(&mut editor.app, TransactionBatch {
                    label: "Delete IK target".into(), ops: vec![SceneOp::Despawn { entity_bits: target.to_bits() }],
                }).ok_or("K5 deletion transaction failed")?;
                removed = Some((target, id));
            }
            let label = format!("{case}-f{frame}");
            samples.insert(label.clone(), sample(&mut editor, output, &label)?);
        }
        if let Some((old, stable_id)) = removed {
            let host = find_host(&mut editor).ok_or("K5 host missing after deletion")?;
            let report = editor.app.world.get::<SpriteIkReadout2D>(host).ok_or("K5 readout missing")?;
            if report.diagnostics.iter().filter(|diagnostic| diagnostic.fault == IkFault2D::TargetMissing).count() != 1 {
                return Err("K5 expected one TargetMissing diagnostic".into());
            }
            editor.state.undo(&mut editor.app).ok_or("K5 Undo failed")?;
            let reopened = editor.app.world.get::<SpriteIk2D>(host).and_then(|ik| ik.solvers.first())
                .and_then(|chain| chain.target.resolve_target(&editor.app.world)).ok_or("K5 target did not reconnect")?;
            if reopened == old || scene_record_id(&editor.app.world, reopened) != Some(stable_id) { return Err("K5 Undo lost the stable target identity".into()); }
            if editor.app.world.get::<SpriteIkReadout2D>(host).is_none_or(|readout| readout.diagnostics.iter().any(|entry| entry.fault == IkFault2D::TargetMissing)) {
                return Err("K5 Undo did not clear TargetMissing".into());
            }
            let label = "K5_TargetLifecycle-f30-undo";
            samples.insert(label.into(), sample(&mut editor, output, label)?);
        }
        editor.state.exit_play_mode(&mut editor.app);
        let host = find_host(&mut editor).ok_or("author IK host missing after Stop")?;
        if capture_binding(&editor, host).as_ref() != Some(&initial_ik) || editor.state.selected != Some(host)
            || editor.state.scene_dirty != dirty || history(&editor) != scene_history
            || authored_transforms(&mut editor, host, &initial_ik) != transforms
            || editor.state.anim2d.dirty() != clip_dirty || clip_state(&editor) != clip_drafts
            || editor.state.anim2d.preview.map(|session| (session.guid, session.tick, session.playing)) != preview
        {
            return Err(format!("{case} Stop did not restore author state").into());
        }
    }
    fs::write(output.join("geometry.json"), serde_json::to_vec_pretty(&json!({ "samples": samples }))?)?;
    println!("Sprite IK 2D Editor captured {} fixed-step samples", samples.len());
    Ok(())
}

fn verify_reopen(editor: &mut Verification, host: Entity) -> Result<Entity, Box<dyn std::error::Error>> {
    let initial = capture_binding(editor, host).ok_or("missing IK before save")?;
    let relative = "assets/sprite-ik-2d/scenes/K5_reopened.mscene.bin";
    let path = editor.state.project_root.join(relative);
    let snapshot = me_scene::capture_scene_document(&mut editor.app.world, "K5 save and reopen");
    crate::scene_document::save_scene_document(&path, relative, &snapshot)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let host = find_host(editor).ok_or("missing IK after reopen")?;
    if editor.state.scene_dirty || capture_binding(editor, host).as_ref() != Some(&initial) {
        return Err("K5 reopen changed the authored binding or marked the scene dirty".into());
    }
    Ok(host)
}

fn authored_transforms(editor: &mut Verification, host: Entity, ik: &me_scene::SerializedSpriteIk2D) -> Vec<me_scene::EntityRecord> {
    let world = &mut editor.app.world;
    let mut ids = Vec::from_iter(scene_record_id(world, host));
    ids.extend(ik.solvers.iter().filter_map(|chain| match chain.target {
        me_render::SerializedIkTargetBinding::Entity(id) => Some(id),
        _ => None,
    }));
    let mut rows: Vec<_> = me_scene::capture_scene_document(world, "K5 author state").entities.into_iter()
        .filter(|row| ids.contains(&row.stable_id)).collect();
    rows.sort_by_key(|row| row.stable_id);
    rows
}

fn history(editor: &Verification) -> (usize, usize) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

fn clip_state(editor: &Verification) -> impl PartialEq + use<> {
    editor.state.anim2d.documents.iter().map(|(&guid, doc)| (guid, (doc.value.clone(), doc.lengths(), doc.dirty())))
        .collect::<std::collections::HashMap<_, _>>()
}

fn find_host(editor: &mut Verification) -> Option<Entity> {
    editor.app.world.query_filtered::<Entity, me_ecs::With<SpriteIk2D>>().iter(&editor.app.world).next()
}

fn capture_binding(editor: &Verification, host: Entity) -> Option<me_scene::SerializedSpriteIk2D> {
    let world = &editor.app.world;
    Some(me_scene::SerializedSpriteIk2D::capture(world.get::<SpriteIk2D>(host)?, |target| world.get::<SceneRecordId>(target).map(|id| id.0)))
}

fn sample(editor: &mut Verification, output: &Path, label: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let (scene, width, height) = editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, skinning_2d::slot(SIZE)).ok_or("Game viewport unavailable")?;
    let world = &editor.app.world;
    let mut hosts = Vec::new();
    for sprite in &scene.sprites {
        let Some(ik) = world.get::<SpriteIk2D>(sprite.entity) else { continue; };
        let geometry = editor.compositor.scene_renderer.evaluate_sprite_skin(&scene, sprite.entity).ok_or("Sprite IK host has no evaluated mesh")?;
        let diagnostics: Vec<_> = world.get::<SpriteIkReadout2D>(sprite.entity).into_iter().flat_map(|readout| &readout.diagnostics)
            .map(|entry| format!("{:?}", entry.fault)).collect();
        let targets: Vec<_> = ik.solvers.iter().filter_map(|chain| match chain.target {
            RuntimeIkTargetBinding::Unassigned => None,
            RuntimeIkTargetBinding::Missing(id) | RuntimeIkTargetBinding::Entity { stable_id: id, .. } => Some(id),
        }).collect();
        hosts.push(json!({ "name": world.get::<SceneName>(sprite.entity).map(|name| &name.0), "geometry": SpriteIkGeometry2D::sample(ik, &geometry), "diagnostics": diagnostics, "target_ids": targets }));
    }
    if hosts.is_empty() { return Err("Game extraction contains no Sprite IK hosts".into()); }
    editor.compositor.capture_prepared_game(&scene, width, height)?.save(output.join(format!("{label}.png")))?;
    Ok(json!({ "steps": editor.state.play_step_count, "hosts": hosts }))
}
