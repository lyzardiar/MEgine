//! Exercise real editor layout and GPU paint at three dock widths.
use super::{Verification, auto_layout::{click, key, node, reveal}, find_named_rect};
use winit::keyboard::{KeyCode, ModifiersState};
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
    let spot = world.spawn((pose, me_render::SpotLight::default())).id();
    let timeline = world.spawn((pose, me_anim::TimelinePlayer { duration: 4.0, time: 1.25, looping: true, ..Default::default() })).id();
    let camera = world.spawn((pose, me_render::Camera3D::default())).id();
    let audio = world.spawn((pose, me_audio::AudioSource::default(), me_audio::AudioListener::default())).id();
    let sprite = world.spawn((pose, me_render::SpriteRenderer::default())).id();
    let body = world.spawn((pose, me_physics::RigidBody3D::default(), me_physics::Collider3D::default())).id();
    let body2d = world.spawn((pose, me_physics::RigidBody2D::default(), me_physics::Collider2D::default())).id();
    let effects = world.spawn((pose, me_vfx::ParticleSystem3D::default())).id();
    let scripts = me_script::ScriptComponents { slots: vec![me_script::ScriptSlot { slot_id: 1, ..Default::default() }], next_slot_id: 2 };
    let actor = world.spawn((pose, me_anim::AnimatorController::default_locomotion(), scripts)).id();
    let cases = [("Mesh", mesh), ("Light", light), ("Spot", spot), ("Timeline", timeline), ("Camera", camera), ("Audio", audio), ("Sprite", sprite),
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
            for (_, n) in tree.iter().filter(|(_, n)| n.name.starts_with("Slider_") && n.name.ends_with("_Val")) {
                let value = n.computed_rect;
                let slider = rect(n.name.trim_end_matches("_Val"));
                assert!(slider.width >= 25.0 && value.width >= 48.0 && slider.x >= body.x && slider.x + slider.width <= value.x + 0.5
                    && value.x + value.width <= body.x + body.width + 0.5, "{name}: {} {slider:?} {value:?}", n.name);
            }
            let headers = tree.iter().filter(|(_, n)| n.children.first().and_then(|id| tree.get(*id)).is_some_and(|c| c.name.ends_with("::chev")) && n.style.fill_color == crate::inspector_style::HEADER).count();
            assert!(headers >= 2, "{name}: missing component header");
            let image = editor.capture_tree(&tree, None, &output.join(format!("{name}-{width}.png"))).unwrap();
            image::imageops::crop_imm(&image, body.x.round() as u32, 0, body.width.round() as u32, image.height()).to_image()
                .save(output.join(format!("{name}-{width}-panel.png"))).unwrap();
        }
        editor.state.selected = Some(mesh);
        editor.state.insp_scroll = 0.0;
        click(&mut editor, "Slider_Metallic_Val");
        assert_eq!(editor.state.numeric_field.as_deref(), Some("Slider_Metallic_Val"));
        let tree = reveal(&mut editor, "Scrub_UvOff_X");
        let panel = node(&tree, "InspectorBody").computed_rect;
        let field = node(&tree, "Slider_Metallic_Val::inp").computed_rect;
        assert!(field.y >= panel.y && field.y + field.height <= panel.y + panel.height);
        let image = editor.capture_tree(&tree, None, &output.join(format!("MaterialEdit-{width}.png"))).unwrap();
        image::imageops::crop_imm(&image, panel.x.round() as u32, 0, panel.width.round() as u32, image.height()).to_image()
            .save(output.join(format!("MaterialEdit-{width}-panel.png"))).unwrap();
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
        click(&mut editor, "OpenAddCompBtn");
        editor.controls.handle_ime_commit("light", &mut editor.state);
        let tree = editor.tree();
        let menu = node(&tree, "ActivePopoverMenu").computed_rect;
        let input = node(&tree, crate::component_search::INPUT).computed_rect;
        let spot = node(&tree, "AddComp_SpotLight").computed_rect;
        assert!(menu.x >= 0.0 && menu.x + menu.width <= editor.dimensions[0] as f32 && spot.y >= input.y + input.height
            && spot.y + spot.height <= menu.y + menu.height + 0.5);
        editor.capture_tree(&tree, None, &output.join(format!("AddComponent-{width}.png"))).unwrap();
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
    }
    texture_roundtrip(editor, &output);
}

fn texture_roundtrip(mut editor: Verification, output: &std::path::Path) {
    use crate::asset_db::MaterialMap;
    use me_asset::{AssetMeta, ImporterKind};
    use me_render::MeshRenderer;
    let project = output.canonicalize().unwrap().join("texture-project");
    let source = project.join("assets/Stone/Surface.png");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 160, 224, 255])).save(&source).unwrap();
    AssetMeta::for_path("assets/Stone/Surface.png", ImporterKind::TextureColor).write(&source).unwrap();
    editor.state.project_root = project.clone();
    editor.state.open_project_assets_dir(project.join("assets"));
    let entity = editor.state.selected.unwrap();
    for map in MaterialMap::ALL {
        click(&mut editor, map.button());
        editor.controls.handle_ime_commit("stone surface", &mut editor.state);
        if map == MaterialMap::Base { editor.capture(&output.join("TexturePicker.png")).unwrap(); }
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
    }
    let assigned = *editor.app.world.get::<MeshRenderer>(entity).unwrap();
    assert!(MaterialMap::ALL.into_iter().all(|map| map.layer(&assigned) > 0));
    click(&mut editor, "SaveMatAssetBtn");
    let mat = editor.state.selected_asset.clone().unwrap();
    assert!(AssetMeta::sidecar_path(&mat).is_file());
    let gpu = editor.gpu.clone();
    let dimensions = editor.dimensions;
    drop(editor);

    let moved = source.with_file_name("Moved.png");
    std::fs::rename(&source, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    let mut reopened = Verification::with_gpu(&project, dimensions, gpu);
    let target = reopened.entity("HeroSphere");
    reopened.state.select_entity(Some(target), &reopened.app);
    reopened.state.show_material_preview = false;
    reopened.app.world.entity_mut(target).insert(MeshRenderer::default());
    let renderer = &mut reopened.compositor.scene_renderer;
    assert_ne!(renderer.upload_albedo_rgba(1, 1, &[255; 4]), 0);
    click(&mut reopened, "MaterialPickBtn");
    reopened.controls.handle_ime_commit("materials herosphere", &mut reopened.state);
    reopened.capture(&output.join("MaterialPicker.png")).unwrap();
    key(&mut reopened, KeyCode::Enter, ModifiersState::empty());
    let loaded = *reopened.app.world.get::<MeshRenderer>(target).unwrap();
    assert_ne!(assigned.albedo_tex, loaded.albedo_tex);
    for map in MaterialMap::ALL {
        assert!(map.layer(&loaded) > 0);
        assert_eq!(reopened.state.texture_path(map.layer(&loaded), map), Some("assets/Stone/Moved.png"));
    }
    assert_eq!(reopened.state.custom_textures.len(), 4);
    assert_eq!(loaded.base_color, assigned.base_color);
    reopened.state.undo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&MeshRenderer::default()));
    reopened.state.redo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&loaded));
}
