use super::{PACK, Result, evidence_dir, require};
use me_app::Time;
use me_scene_importer::particle_prewarm_evidence as ppw;
use std::{fs, path::Path};

pub(super) fn run(output: &Path) -> Result {
    let output = evidence_dir(output)?;
    let project = output.join("project");
    let assets = project.join("assets");
    let source = Path::new(PACK).join("scenes/Main.mscene.ron");
    ppw::prepare(&project, me_scene_importer::load_scene_ron(&source)?)?;
    for &(name, relative, last_frame) in ppw::REPLAYS {
        let path = project.join(relative);
        let mut app = crate::build_editor_app(true);
        let mut state = crate::state::EditorState::for_project(project.clone(), assets.clone());
        state.open_scene_document(&path, &mut app)?;
        app.world.resource_mut::<Time>().fixed_dt = ppw::DT;
        state.enter_play_mode(&mut app);
        require(state.is_playing, "Editor Game failed to enter Play")?;
        state.is_paused = true;
        let mut frames = vec![ppw::sample(&app.world, &path, 0)?];
        for frame in 1..=last_frame {
            state.step_play_frame(&mut app);
            frames.push(ppw::sample(&app.world, &path, frame)?);
        }
        state.exit_play_mode(&mut app);
        fs::write(output.join(format!("editor-{name}.json")), serde_json::to_vec_pretty(&serde_json::json!({ "frames": frames }))?)?;
        println!("Editor {name} replay: F0 through F{last_frame}");
    }
    Ok(())
}
