use super::*;
use crate::control_actions::handle_unity_command;
use crate::state::{EditorLayout, FocusPanel, OpenMenu};
use crate::tool_actions::apply_tool_slider;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::TransactionLog;

struct Editor {
    state: EditorState,
    app: App,
}

impl Editor {
    fn new() -> (Self, Entity) {
        let mut editor = Self {
            state: EditorState::default(),
            app: crate::build_editor_app(true),
        };
        editor.state.apply_layout(EditorLayout::Default);
        editor.state.new_2d_scene(&mut editor.app);
        let entity = editor.state.selected.unwrap();
        editor.state.pick_object(&mut editor.app, Some(entity), FocusPanel::Hierarchy, false, false);
        (editor, entity)
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn cmd(&mut self, name: &str) {
        assert!(handle_unity_command(name, &mut self.state, &mut self.app, None), "unhandled command {name}");
    }

    fn drag(&mut self, id: &str, t: f32) {
        assert!(apply_tool_slider(id, t, &mut self.state, &mut self.app), "unhandled slider {id}");
    }

    fn vol(&self, entity: Entity) -> Option<PostProcessVolume3D> {
        self.app.world.get::<PostProcessVolume3D>(entity).copied()
    }

    fn history(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }
}

fn find_menu_item<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a MenuEntry> {
    for entry in entries {
        match entry {
            MenuEntry::Item { id: key, .. } if key == id => return Some(entry),
            MenuEntry::Submenu { children, .. } => {
                if let Some(found) = find_menu_item(children, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

#[test]
fn add_component_menu_mounts_volume_and_guards_duplicates() {
    let (mut editor, entity) = Editor::new();
    let before = editor.history();
    editor.state.open_menu = OpenMenu::AddComponent;
    crate::component_search::reset(&mut editor.state);
    let entries = crate::menus::add_component_entries(&editor.state, &editor.app);
    assert!(matches!(find_menu_item(&entries, ADD_COMPONENT), Some(MenuEntry::Item { enabled: true, .. })));

    editor.cmd(ADD_COMPONENT);
    assert_eq!(editor.vol(entity), Some(PostProcessVolume3D::default()));
    assert_eq!(editor.history(), before + 1);
    assert!(find_rect(&editor.tree(), FOLD).is_some());

    editor.state.open_menu = OpenMenu::AddComponent;
    crate::component_search::reset(&mut editor.state);
    let entries = crate::menus::add_component_entries(&editor.state, &editor.app);
    assert!(matches!(
        find_menu_item(&entries, ADD_COMPONENT),
        Some(MenuEntry::Item { enabled: false, shortcut, .. }) if shortcut == "Already added"
    ));

    editor.cmd(ADD_COMPONENT);
    assert_eq!(editor.history(), before + 1);
}

#[test]
fn inspector_edits_global_shape_weights_priority_overrides_undo_redo_and_remove() {
    let (mut editor, entity) = Editor::new();
    let bits = entity.to_bits();
    let before = editor.history();

    editor.state.open_menu = OpenMenu::AddComponent;
    crate::component_search::reset(&mut editor.state);
    editor.cmd(ADD_COMPONENT);
    assert_eq!(editor.history(), before + 1);

    // Toggle Is Global hides shape controls and persists via transaction.
    let tree = editor.tree();
    assert!(find_rect(&tree, &format!("PpvShapeBoxBtn@{bits}")).is_some());
    assert!(find_rect(&tree, &format!("Slider_PpvBlendDist@{bits}")).is_some());

    editor.cmd(&format!("PpvGlobalToggle@{bits}"));
    assert!(editor.vol(entity).unwrap().is_global);
    let tree = editor.tree();
    assert!(find_rect(&tree, &format!("PpvShapeBoxBtn@{bits}")).is_none());
    assert!(find_rect(&tree, &format!("Slider_PpvBlendDist@{bits}")).is_none());

    editor.cmd(&format!("PpvGlobalToggle@{bits}"));
    assert!(!editor.vol(entity).unwrap().is_global);

    // Switch shape Box -> Sphere -> Box and step size.
    editor.cmd(&format!("PpvShapeSphereBtn@{bits}"));
    assert_eq!(editor.vol(entity).unwrap().shape, PostProcessVolumeShape::Sphere { radius: 5.0 });
    editor.cmd(&format!("PpvSizeIncBtn@{bits}"));
    assert_eq!(editor.vol(entity).unwrap().shape, PostProcessVolumeShape::Sphere { radius: 5.5 });
    editor.cmd(&format!("PpvShapeBoxBtn@{bits}"));
    assert_eq!(editor.vol(entity).unwrap().shape, PostProcessVolumeShape::Box { half_extents: [5.5, 5.5, 5.5] });

    // Adjust Weight, Priority, Blend Distance.
    editor.drag(&format!("Slider_PpvWeight@{bits}"), 0.25);
    assert!((editor.vol(entity).unwrap().weight - 0.25).abs() < 1e-5);
    editor.drag(&format!("Slider_PpvBlendDist@{bits}"), 0.5);
    assert!((editor.vol(entity).unwrap().blend_distance - 10.0).abs() < 1e-5);
    editor.cmd(&format!("PpvPriorityIncBtn@{bits}"));
    editor.cmd(&format!("PpvPriorityIncBtn@{bits}"));
    editor.cmd(&format!("PpvPriorityDecBtn@{bits}"));
    assert_eq!(editor.vol(entity).unwrap().priority, 1);

    // Toggle and adjust Exposure EV, Bloom, Color Grading, and Vignette overrides.
    editor.cmd(&format!("PpvExposureToggle@{bits}"));
    assert_eq!(editor.vol(entity).unwrap().exposure_ev, Some(0.0));
    editor.drag(&format!("Slider_PpvExposure@{bits}"), 0.75);
    assert!((editor.vol(entity).unwrap().exposure_ev.unwrap() - 4.0).abs() < 1e-4);

    editor.cmd(&format!("PpvBloomToggle@{bits}"));
    editor.drag(&format!("Slider_PpvBloom@{bits}"), 0.5);
    assert!((editor.vol(entity).unwrap().bloom_intensity.unwrap() - 2.0).abs() < 1e-4);

    editor.cmd(&format!("PpvColorGradingToggle@{bits}"));
    editor.drag(&format!("Slider_PpvColorTemp@{bits}"), 0.75);
    editor.drag(&format!("Slider_PpvColorSat@{bits}"), 0.25);
    let cg = editor.vol(entity).unwrap().color_grading.unwrap();
    assert!(cg.enabled);
    assert!((cg.temperature - 0.5).abs() < 1e-4);
    assert!((cg.saturation + 0.5).abs() < 1e-4);

    editor.cmd(&format!("PpvVignetteToggle@{bits}"));
    editor.drag(&format!("Slider_PpvVignetteIntensity@{bits}"), 0.6);
    let vig = editor.vol(entity).unwrap().vignette.unwrap();
    assert!(vig.enabled);
    assert!((vig.intensity - 0.6).abs() < 1e-4);

    // Non-finite slider input is rejected without mutating state.
    let snapshot = editor.vol(entity).unwrap();
    assert!(!apply_tool_slider(&format!("Slider_PpvWeight@{bits}"), f32::NAN, &mut editor.state, &mut editor.app));
    assert_eq!(editor.vol(entity).unwrap(), snapshot);

    // Undo/Redo around removal.
    let before_remove = editor.vol(entity).unwrap();
    let history_before_remove = editor.history();
    editor.cmd(&format!("RemovePpvBtn@{bits}"));
    assert!(editor.vol(entity).is_none());
    assert_eq!(editor.history(), history_before_remove + 1);

    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.vol(entity), Some(before_remove));

    editor.state.redo(&mut editor.app).unwrap();
    assert!(editor.vol(entity).is_none());
}
