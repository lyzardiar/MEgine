use super::*;
use me_script::{ScriptSessionOptions, begin_play_session, end_play_session};

#[test]
fn capsule_cast_2d_fixture_exercises_production_script_host_at_each_step() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/physics-2d-capsule-cast").canonicalize().unwrap();
    let scene = crate::format::load_fixture_ron_as_current(&project.join(SCENE)).unwrap();
    let mut app = me_app::App::new();
    app.add_plugin(me_physics::PhysicsPlugin);
    app.add_plugin(me_script::ScriptPlugin);
    crate::format::try_restore_scene_snapshot(&mut app.world, &scene).unwrap();
    me_physics::sync_bodies_and_colliders_2d(&mut app.world);
    let options = ScriptSessionOptions::editor(&project, None).with_adapter(crate::SceneScriptHost);
    begin_play_session(&mut app.world, options).unwrap();
    let mut report = Report::default();
    report.collect(&mut app.world, 0);
    for step in 1..=LAST_STEP {
        app.tick_fixed_once();
        report.collect(&mut app.world, step);
    }
    end_play_session(&mut app.world);
    assert!(report.errors.is_empty(), "{}", report.errors.join("\n"));
    assert_eq!(report.cases.len(), (LAST_STEP as usize + 1) * CASES.len());
    for case in &report.cases {
        if let Details::Diagnostic(message) = &case.details {
            panic!("{} {:?} step {}: {message}", case.id, case.phase, case.step);
        }
        assert!(case.passed, "{} {:?} step {}", case.id, case.phase, case.step);
    }
}
