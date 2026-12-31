use super::*;
use crate::frame_pacing_api::FramePacingRuntime;
use me_project::frame_pacing::ProjectFramePacing;

#[test]
fn frame_pacing_script_settings_are_validated_and_commit_with_the_callback() {
    let project = Project::new();
    project.write("assets/pacing.js", r#"
        const same = (value, expected) => { if (value !== expected) throw Error(`${value} !== ${expected}`); };
        globalThis.adjust = () => {
            const pacing = ME.framePacing;
            same(pacing.getTargetFrameRate(), 35);
            same(pacing.getVSync(), true);
            for (const bad of [0, -1, 1.5, 1001, undefined, "60", Infinity]) same(pacing.setTargetFrameRate(bad), false);
            same(pacing.setVSync(0), false);
            same(pacing.setTargetFrameRate(50), true);
            same(pacing.setVSync(false), true);
            same(pacing.getTargetFrameRate(), 50);
            same(pacing.getVSync(), false);
        };
        globalThis.discard = () => {
            same(ME.framePacing.setTargetFrameRate(25), true);
            same(ME.framePacing.setVSync(true), true);
            throw Error("discard frame settings");
        };
        globalThis.removeCap = () => {
            same(ME.framePacing.getTargetFrameRate(), 50);
            same(ME.framePacing.getVSync(), false);
            same(ME.framePacing.setTargetFrameRate(null), true);
            same(ME.framePacing.getTargetFrameRate(), null);
        };
    "#);
    let mut app = app();
    app.world.insert_resource(FramePacingRuntime(ProjectFramePacing { target_frame_rate: Some(35), ..Default::default() }));
    let actor = app.world.spawn(TestScene::new("actor", 1)).id();
    let options = ScriptSessionOptions::player(project.root(), Some("assets/pacing.js".into())).with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();
    call_canvas_global_callback(&mut app.world, actor, "adjust", 1).unwrap();
    let error = call_canvas_global_callback(&mut app.world, actor, "discard", 1).unwrap_err();
    assert!(error.to_string().contains("discard frame settings"));
    let settings = app.world.resource::<FramePacingRuntime>().0;
    assert_eq!(settings.target_frame_rate, Some(50));
    assert!(!settings.vsync);
    call_canvas_global_callback(&mut app.world, actor, "removeCap", 1).unwrap();
    assert_eq!(app.world.resource::<FramePacingRuntime>().0.target_frame_rate, None);
}
