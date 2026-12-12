//! Exercise real editor layout and GPU paint at three dock widths.
use super::{Verification, find_named_rect};
use me_ui::{DockNode, DockTab, SplitAxis};

#[test]
#[ignore = "offscreen component Inspector screenshots require a GPU"]
fn component_inspectors_offscreen() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INSPECTOR_OUTPUT").map(std::path::PathBuf::from).unwrap_or_else(|| root.join("tmp/docs-artifacts/inspector-all/components"));
    std::fs::create_dir_all(&output).unwrap();
    let mut editor = Verification::new(&root).unwrap();
    let mesh = editor.entity("HeroSphere");
    let world = &mut editor.app.world;
    let pose = me_ecs::LocalTransform::IDENTITY;
    let light = world.spawn((pose, me_render::PointLight::default())).id();
    let camera = world.spawn((pose, me_render::Camera3D::default())).id();
    let audio = world.spawn((pose, me_audio::AudioSource::default(), me_audio::AudioListener::default())).id();
    let sprite = world.spawn((pose, me_render::SpriteRenderer::default())).id();
    let body = world.spawn((pose, me_physics::RigidBody3D::default(), me_physics::Collider3D::default())).id();
    let body2d = world.spawn((pose, me_physics::RigidBody2D::default(), me_physics::Collider2D::default())).id();
    let effects = world.spawn((pose, me_vfx::ParticleSystem3D::default())).id();
    let scripts = me_script::ScriptComponents { slots: vec![me_script::ScriptSlot { slot_id: 1, ..Default::default() }], next_slot_id: 2 };
    let actor = world.spawn((pose, me_anim::AnimatorController::default_locomotion(), scripts)).id();
    let cases = [("Mesh", mesh), ("Light", light), ("Camera", camera), ("Audio", audio), ("Sprite", sprite),
        ("Physics", body), ("Physics2D", body2d), ("Particles", effects), ("Actor", actor)];
    for (name, entity) in cases {
        if entity != mesh { editor.app.world.entity_mut(entity).insert(me_scene::SceneName(name.into())); }
    }
    editor.state.show_activity_bar = false;
    editor.state.show_material_preview = false;
    editor.state.dock.maximized = None;
    editor.state.focus_panel = crate::state::FocusPanel::Inspector;
    for width in [200.0, 320.0, 440.0] {
        let tabs = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let span = editor.dimensions[0] as f32 - crate::dock_host::DOCK_SPLIT_PX;
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - width) / span, first: tabs("scene_view"), second: tabs("inspector") };
        for (name, entity) in cases {
            editor.state.selected = Some(entity);
            editor.state.insp_scroll = 0.0;
            let tree = editor.tree();
            let rect = |id| find_named_rect(&tree, id).unwrap_or_else(|| panic!("{name}: missing {id}"));
            let body = rect("InspectorBody");
            assert!((body.width - width).abs() <= 1.0, "{name}: {body:?}");
            for id in ["InspEntityName", "InspTagPick", "Fold_Transform", "Scrub_Pos_X", "Scrub_Scale_Z", "OpenAddCompBtn"] {
                let r = rect(id);
                assert!(r.width >= 20.0 && r.x >= body.x && r.x + r.width <= body.x + body.width + 0.5, "{name} {id}: {r:?}");
            }
            if name == "Light" {
                let thumb = rect("SliderFill::thumb");
                let slider = rect("Slider_LightIntensity");
                assert!(thumb.width >= 12.0 && thumb.x >= slider.x && thumb.x + thumb.width <= slider.x + slider.width + 1.0);
            }
            let headers = tree.iter().filter(|(_, n)| n.children.first().and_then(|id| tree.get(*id)).is_some_and(|c| c.name.ends_with("::chev")) && n.style.fill_color == crate::inspector_style::HEADER).count();
            assert!(headers >= 2, "{name}: missing component header");
            let image = editor.capture_tree(&tree, None, &output.join(format!("{name}-{width}.png"))).unwrap();
            image::imageops::crop_imm(&image, body.x.round() as u32, 0, body.width.round() as u32, image.height()).to_image()
                .save(output.join(format!("{name}-{width}-panel.png"))).unwrap();
        }
    }
}
