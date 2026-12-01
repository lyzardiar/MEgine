//! Exercise the production ScriptHostAdapter and Canvas draw reads without a graphics device.

use bevy_ecs::schedule::IntoScheduleConfigs;
use me_app::{App, Stage, Time};
use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_ecs::{Changed, Entity, LocalTransform, ParentEntity, Resource, World};
use me_platform::MouseButton;
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, SceneName, SceneScriptHost, UiButton, UiCanvas, UiImage};
use me_script::{ScriptComponents, ScriptFixedUpdate, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, begin_play_session, end_play_session};
use me_ui_bridge::{CanvasRuntime, CanvasViewport, PointerAction};
use std::{fs, path::PathBuf};

const BEHAVIOR: &str = r#"
    export default {
        onCanvasClick(ctx, count) {
            if (count === 1) ctx.setImageFillAmount(0.25);
            else ctx.setImageFill({amount: 0.75, origin: 0, method: "Horizontal", drawMode: "Filled", clockwise: true});
        },
        onFixedUpdate(ctx) {
            if (ctx.getImageFillAmount() !== 0.25) throw Error("missing click commit");
            ME.setImageFillAmount(ctx.entity, 0.5);
        },
        onUpdate(ctx) {
            if (ME.getImageFillAmount(ctx.entity) !== 0.5) throw Error("missing fixed commit");
            ctx.setImageFill({amount: 0.75});
        }
    };
"#;

struct ScriptProject(PathBuf);

impl ScriptProject {
    fn new() -> Self {
        let parent = std::env::var_os("CARGO_TARGET_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let root = parent.join(format!("mengine-image-fill-script-{}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("assets/fill.js"), BEHAVIOR).unwrap();
        Self(root)
    }
}

impl Drop for ScriptProject {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[derive(Default, Resource)]
struct FrameWidths {
    fixed: Vec<f32>,
    extract: Vec<f32>,
}

fn width(world: &World, owner: Entity) -> f32 {
    world.resource::<CanvasRuntime>().draw_commands(world, |_, _, _| None)
        .iter().find(|draw| draw.entity == owner).unwrap().rect.width
}

fn click(world: &mut World) -> u32 {
    world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
        let position = Some([320.0, 240.0]);
        assert!(canvas.handle_pointer(world, position, PointerAction::Press(MouseButton::Left)).is_none());
        canvas.handle_pointer(world, position, PointerAction::Release(MouseButton::Left)).unwrap().count
    })
}

#[test]
fn image_fill_script_commits_click_fixed_and_update_before_canvas_reads_and_restores_on_stop() {
    let project = ScriptProject::new();
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let canvas = app.world.spawn((LocalTransform::IDENTITY, UiCanvas::default(),
        CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let image = UiImage { draw_mode: SpriteDrawMode::Filled, corner_radius: 6.0,
        fill: ImageFillConfig { method: ImageFillMethod::Horizontal, amount: 0.125, ..ImageFillConfig::DEFAULT }, ..Default::default() };
    let slot = ScriptSlot { slot_id: 1, script_path: "assets/fill.js".into(), ..Default::default() };
    let owner = app.world.spawn((SceneName("Gauge".into()), LocalTransform::IDENTITY, ParentEntity(canvas),
        RectTransform { size_delta: [240.0, 80.0], ..Default::default() },
        UiButton::default(), image.clone(), ScriptComponents::from_slots(vec![slot], 2))).id();
    let authoring = me_scene::capture_scene_snapshot(&mut app.world, "Before Play");
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut app.world, CanvasViewport::from_target(640, 480, 1.0));
    app.world.insert_resource(runtime);
    app.world.init_resource::<FrameWidths>();
    app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
        let observed = width(world, owner);
        world.resource_mut::<FrameWidths>().fixed.push(observed);
    }).after(ScriptFixedUpdate));
    app.add_systems(Stage::RenderExtract, move |world: &mut World| {
        let observed = width(world, owner);
        world.resource_mut::<FrameWidths>().extract.push(observed);
    });
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(&project.0, None).with_adapter(SceneScriptHost)).unwrap();
    assert_eq!(width(&app.world, owner), 30.0);

    let frame = app.world.resource::<Time>().frame_count;
    assert_eq!(click(&mut app.world), 1);
    assert_eq!(app.world.resource::<Time>().frame_count, frame);
    assert_eq!(width(&app.world, owner), 60.0);
    app.tick(0.125);
    assert_eq!(app.world.resource::<Time>().frame_count, frame + 1);
    let observed = app.world.resource::<FrameWidths>();
    assert_eq!(observed.fixed, [120.0]);
    assert_eq!(observed.extract, [180.0]);
    assert_eq!(width(&app.world, owner), 180.0);
    assert_eq!(app.world.get::<UiImage>(owner).unwrap().corner_radius, 6.0);

    app.world.clear_trackers();
    assert_eq!(click(&mut app.world), 2);
    assert_eq!(app.world.query_filtered::<Entity, Changed<UiImage>>().iter(&app.world).count(), 0);
    assert_eq!(app.world.get::<UiImage>(owner).unwrap().fill.amount, 0.75);
    assert!(app.world.non_send_mut::<ScriptHost>().drain_logs().is_empty());

    end_play_session(&mut app.world);
    let restored = me_scene::restore_scene_snapshot(&mut app.world, &authoring);
    assert_eq!(app.world.get::<UiImage>(restored[&owner.to_bits()]), Some(&image));
}
