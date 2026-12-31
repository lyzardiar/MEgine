use super::*;
use crate::quality_api::QualityRuntime;
use me_project::quality_settings::ProjectQualitySettings;

#[test]
fn quality_script_api_supports_reads_index_name_validation_and_rollback() {
    let project = Project::new();
    project.write(
        "assets/quality.js",
        r#"
        const same = (value, expected) => {
            if (value !== expected) throw Error(`${value} !== ${expected}`);
        };
        const throwsType = (fn) => {
            try { fn(); } catch (err) {
                if (err instanceof TypeError) return;
                throw Error(`expected TypeError, got ${err}`);
            }
            throw Error("expected TypeError");
        };
        globalThis.inspectAndSwitch = () => {
            const q = ME.quality;
            same(q.getLevelCount(), 4);
            same(q.getLevel(), 3);
            same(q.getLevelName(), "Ultra");
            same(q.getLevelName(0), "Performant");
            same(q.getLevelName(99), null);
            same(q.getLevelName(-1), null);
            same(q.getLevelNames().join(","), "Performant,Balanced,HighFidelity,Ultra");

            for (const bad of [-1, 4, 1.5, NaN, Infinity, "missing", ""]) {
                same(q.setLevel(bad), false);
            }
            for (const invalidType of [undefined, null, true, {}, []]) {
                throwsType(() => q.setLevel(invalidType));
            }
            same(q.setLevel(1), true);
            same(q.getLevel(), 1);
            same(q.getLevelName(), "Balanced");
        };
        globalThis.switchByName = () => {
            same(ME.quality.setLevel("highfidelity"), true);
            same(ME.quality.getLevel(), 2);
            same(ME.quality.getLevelName(), "HighFidelity");
        };
        globalThis.rollbackOnThrow = () => {
            same(ME.quality.setLevel(0), true);
            same(ME.quality.getLevel(), 0);
            throw Error("discard quality change");
        };
    "#,
    );
    let mut app = app();
    app.world.insert_resource(QualityRuntime(ProjectQualitySettings::default()));
    let actor = app.world.spawn(TestScene::new("actor", 1)).id();
    let options = ScriptSessionOptions::player(project.root(), Some("assets/quality.js".into()))
        .with_adapter(TestAdapter);
    begin_play_session(&mut app.world, options).unwrap();

    call_canvas_global_callback(&mut app.world, actor, "inspectAndSwitch", 1).unwrap();
    assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 1);

    call_canvas_global_callback(&mut app.world, actor, "switchByName", 1).unwrap();
    assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 2);

    let err = call_canvas_global_callback(&mut app.world, actor, "rollbackOnThrow", 1).unwrap_err();
    assert!(err.to_string().contains("discard quality change"));
    assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 2);
}
