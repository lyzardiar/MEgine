use super::{PACK, Result, evidence_dir, require};
use me_app::Time;
use me_scene::particle_prewarm_evidence as ppw;
use std::{fs, path::Path};

pub(super) fn run(output: &Path) -> Result {
    let output = evidence_dir(output)?;
    let project = output.join("project");
    let assets = project.join("assets");
    fs::create_dir_all(&assets)?;
    let source = Path::new(PACK).join("scenes/Main.mscene.ron");
    let scene = ppw::scene(me_scene::load_scene_ron(&source)?)?;
    let path = assets.join("ParticlePrewarmReplay.mscene.ron");
    me_scene::save_scene_ron(&path, &scene)?;
    let mut app = crate::build_editor_app(true);
    let mut state = crate::state::EditorState::for_project(project, assets);
    state.open_scene_document(&path, &mut app)?;
    app.world.resource_mut::<Time>().fixed_dt = ppw::DT;
    state.enter_play_mode(&mut app);
    require(state.is_playing, "Editor Game failed to enter Play")?;
    state.is_paused = true;
    let mut frames = vec![ppw::sample(&app.world, 0)?];
    for frame in 1..=2 {
        state.step_play_frame(&mut app);
        frames.push(ppw::sample(&app.world, frame)?);
    }
    state.exit_play_mode(&mut app);
    fs::write(output.join("editor-ppw.json"), serde_json::to_vec_pretty(&serde_json::json!({ "frames": frames }))?)?;
    println!("Editor PPW replay: 5 emitters, F0 through F2");
    Ok(())
}
