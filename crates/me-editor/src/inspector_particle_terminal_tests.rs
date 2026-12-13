use super::*;
use me_ecs::{LocalTransform, SceneRecordId};
use me_scene::SceneName;
use me_vfx::{ParticleSystem3D, ParticleTrails2D};

fn items(ed: &Editor, anchor: &str) -> Vec<(String, String, bool)> {
    crate::inspector_particle_2d::picker_entries(&ed.state, &ed.app, anchor)
        .unwrap()
        .into_iter()
        .filter_map(|row| match row {
            MenuEntry::Item { id, label, enabled, .. } => Some((id, label, enabled)),
            _ => None,
        })
        .collect()
}

fn dispatch(ed: &mut Editor, id: &str) {
    assert!(
        crate::control_actions::handle_unity_command(id, &mut ed.state, &mut ed.app, None),
        "{id}"
    );
}

#[test]
fn particle_sub_emitter_empty_menu_disables_placeholder_and_keeps_slots_unset() {
    let mut ed = Editor::new();
    ed.attach_fixture(ParticleSystem2D::default());
    ed.app.world.spawn((
        LocalTransform::IDENTITY,
        SceneName("Ineligible".into()),
        ParticleSystem2D::default(),
    ));
    for picker in ["Particle2DSubCollision", "Particle2DSubLifetime"] {
        dispatch(&mut ed, picker);
        assert_eq!(ed.state.canvas_picker.as_deref(), Some(picker));
        assert_eq!(
            items(&ed, picker),
            [("Particle2DSubNoTargets".into(), "No eligible targets".into(), false)]
        );
        assert!(find_rect(&ed.tree(), "Particle2DSubNoTargets").is_none());
        assert!(ed.settings().sub_emitters.is_empty());
        assert_eq!(ed.history(), (0, 0));
        ed.state.close_menus();
    }
}

#[test]
fn particle_sub_emitter_pointer_pages_follow_current_sorted_candidates() {
    const PICKER: &str = "Particle2DSubCollision";
    let mut ed = Editor::new();
    let source = ed.attach_fixture(ParticleSystem2D::default());
    let children: Vec<_> = (0..25)
        .map(|index| {
            ed.app
                .world
                .spawn((
                    LocalTransform::IDENTITY,
                    SceneRecordId(100 + index),
                    SceneName(format!("Child {index:02}")),
                    ParticleSystem2D {
                        trigger_only: true,
                        ..Default::default()
                    },
                ))
                .id()
        })
        .collect();
    let labels = |ed: &Editor| {
        items(ed, PICKER)
            .into_iter()
            .filter(|(id, _, _)| id.starts_with("CanvasPick_Particle2DSubCollision_"))
            .map(|(_, label, _)| label)
            .collect::<Vec<_>>()
    };
    let expected = |lo: u32, hi: u32| (lo..hi).map(|index| format!("Child {index:02}")).collect::<Vec<_>>();
    ed.click("Particle2DFoldSubEmitters");
    ed.click(PICKER);
    assert_eq!(labels(&ed), expected(0, 12));
    ed.click("CanvasPickerNext");
    assert_eq!(ed.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(labels(&ed), expected(12, 24));
    ed.click("CanvasPickerNext");
    assert_eq!(labels(&ed), expected(24, 25));
    assert!(!items(&ed, PICKER).iter().any(|(id, _, _)| id == "CanvasPickerNext"));

    for &entity in &children[13..] {
        ed.app.world.despawn(entity);
    }
    assert_eq!(labels(&ed), expected(12, 13));
    ed.click("CanvasPickerPrevious");
    assert_eq!(ed.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(labels(&ed), expected(0, 12));
    assert!(!items(&ed, PICKER).iter().any(|(id, _, _)| id == "CanvasPickerPrevious"));
    assert_eq!(ed.history(), (0, 0));

    ed.click("CanvasPickerNext");
    ed.click(&format!("CanvasPick_{PICKER}_{:x}-{:x}", source.to_bits(), children[12].to_bits()));
    assert_eq!(ed.settings().sub_emitters.on_collision.unwrap().target.record_id(), 112);
    assert_eq!(ed.history(), (1, 0));
    ed.state.undo(&mut ed.app).unwrap();
    assert!(ed.settings().sub_emitters.is_empty());
}

#[test]
fn particle_3d_topbar_attaches_only_to_unlocked_hierarchy_selection() {
    let mut ed = Editor::new();
    let inspected = ed.state.selected.unwrap();
    let selected = ed.app.world.spawn(LocalTransform::IDENTITY).id();
    ed.state.select_entity(Some(selected), &ed.app);
    ed.state.inspector_locked = true;
    ed.state.locked_entity = Some(inspected);
    let menu_enabled = |ed: &Editor| {
        matches!(
            crate::inspector_particle_3d::add_entry(&ed.state, &ed.app, Some(selected), false),
            MenuEntry::Item { id, enabled: true, .. } if id == "AddParticle3D"
        )
    };
    assert!(menu_enabled(&ed));
    ed.state.locked_entities.insert(selected.to_bits());
    assert!(!menu_enabled(&ed));
    dispatch(&mut ed, "AddParticle3D");
    assert!(ed.app.world.get::<ParticleSystem3D>(selected).is_none());
    assert_eq!(ed.history(), (0, 0));
    ed.state.locked_entities.remove(&selected.to_bits());
    ed.state.open_menu = OpenMenu::Component;
    ed.state.submenu_id = Some("comp-effects".into());
    ed.click("AddParticle3D");
    assert_eq!(ed.app.world.get::<ParticleSystem3D>(selected), Some(&ParticleSystem3D::default()));
    assert!(ed.app.world.get::<ParticleSystem3D>(inspected).is_none());
    assert!(!menu_enabled(&ed));
    dispatch(&mut ed, "AddParticle3D");
    assert_eq!(ed.history(), (1, 0));
    ed.state.undo(&mut ed.app).unwrap();
    assert!(ed.app.world.get::<ParticleSystem3D>(selected).is_none());
}

#[test]
fn particle_prefab_menu_lists_disabled_field_keys_and_exact_empty_state() {
    use me_scene::format::{PrefabAsset, capture_scene_document};
    let (mut ed, _, _project) = flipbook_sprite();
    let entity = ed.attach_fixture(ParticleSystem2D::default());
    let scene = capture_scene_document(&mut ed.app.world, "Particle picker");
    let record = scene
        .entities
        .into_iter()
        .find(|record| record.particle_system_2d.is_some())
        .unwrap();
    let id = record.stable_id;
    let prefab = PrefabAsset {
        schema_version: scene.schema_version,
        name: "Emitter".into(),
        entities: vec![record],
    };
    let path = ed.state.assets_root.join("picker-test.prefab.ron");
    std::fs::write(&path, ron::ser::to_string(&prefab).unwrap()).unwrap();
    let disk = std::fs::read(&path).unwrap();
    ed.state.particle_inspector.prefab.register(&path, &prefab, &[(id, entity)].into());

    const PICKER: &str = crate::particle_prefab::PICKER;
    dispatch(&mut ed, PICKER);
    assert_eq!(ed.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(
        items(&ed, PICKER),
        [(format!("{PICKER}::empty"), "No particle overrides".into(), false)]
    );
    let mut edited = ed.settings().clone();
    edited.prewarm = true;
    edited.trails = Some(ParticleTrails2D::default());
    ed.app.world.entity_mut(entity).insert(edited.clone());

    // A previously displayed Apply action must not write through the current empty menu.
    dispatch(&mut ed, &format!("CanvasPick_{PICKER}_ApplyTrails"));
    assert_eq!(std::fs::read(&path).unwrap(), disk);
    ed.state.close_menus();
    dispatch(&mut ed, PICKER);
    let expected = ["Prewarm", "Trails"]
        .into_iter()
        .flat_map(|field| {
            [
                (
                    format!("{PICKER}::key-{field}"),
                    format!("particle_system_2d.{}", field.to_lowercase()),
                    false,
                ),
                (format!("CanvasPick_{PICKER}_Revert{field}"), format!("Revert {field}"), true),
                (format!("CanvasPick_{PICKER}_Apply{field}"), format!("Apply {field}"), true),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(items(&ed, PICKER), expected);
    assert_eq!(ed.settings(), &edited);
    assert_eq!(ed.history(), (0, 0));
    assert_eq!(std::fs::read(&path).unwrap(), disk);
}
