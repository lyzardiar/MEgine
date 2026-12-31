use super::*;
use crate::{controls_ctx::hover_name, game_input::canvas_viewport};
use me_app::App;
use me_scene::{RectTransform, SceneName, ScrollRect};
use me_ui::{UiNode, UiRect};
use me_ui_bridge::{CanvasRuntime, CanvasView};
use std::path::Path;

const HANDLE: &str = "Slot_ScrollbarHandle";
const TARGET: &str = "Slot_ScrollbarScrollRect";
const LOCATE: &str = "Btn_ScrollbarScrollRectPing";
const CLEAR: &str = "Btn_ScrollbarScrollRectClear";

struct Inspector { app: App, state: EditorState, bar: Entity, content: Entity }

impl Inspector {
    fn new() -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-scrollbar/assets/scenes/Main.mscene.ron");
        let scene = me_scene_importer::load_scene_ron(&path).unwrap();
        let entities = me_scene::restore_scene_snapshot(&mut app.world, &scene);
        let bar = entities[&40];
        let mut state = EditorState::default();
        state.select_entity(Some(bar), &app);
        Self { app, state, bar, content: entities[&22] }
    }

    fn form(&self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(640.0), clip_children: true, ..Default::default() });
        tree.set_root(root);
        super::super::build(&mut tree, &self.app, &self.state, root, self.bar);
        tree.compute_layout(width, 640.0);
        tree
    }

    fn layout(&mut self) {
        self.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
            runtime.layout_frame(world, CanvasView::new(2, canvas_viewport([400.0, 300.0], [400, 300]), None));
        });
    }
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a UiNode { tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}")).1 }
fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }
fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let WidgetKind::Label { text, .. } = &node(tree, id).kind else { panic!("{id} is not a label"); };
    text
}
fn hit(tree: &UiTree, id: &str) -> String {
    let rect = rect(tree, id);
    hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
}

#[test]
fn narrow_slots_hit_their_own_centers_and_keep_repair_actions() {
    let mut inspector = Inspector::new();
    let tree = inspector.form(200.0);
    for (slot, locate, clear) in [(HANDLE, "Btn_ScrollbarHandlePing", "Btn_ScrollbarHandleClear"), (TARGET, LOCATE, CLEAR)] {
        let title = rect(&tree, &format!("{slot}::Label"));
        let pick = rect(&tree, slot);
        let left = rect(&tree, locate);
        let right = rect(&tree, clear);
        assert_eq!((title.height, pick.x, pick.y - title.y, pick.width, pick.height), (16.0, 8.0, 18.0, 184.0, 24.0));
        assert_eq!((left.x, left.y - title.y, left.width, left.height), (8.0, 46.0, 90.0, 24.0));
        assert_eq!((right.x, right.y, right.width, right.height), (102.0, left.y, 90.0, 24.0));
        for id in [slot, locate, clear] { assert_eq!(hit(&tree, id), id); }
        let gap = hover_name(&tree, 100.0, left.y + 12.0);
        assert!(gap != locate && gap != clear);
    }
    let wide = inspector.form(300.0);
    assert!(rect(&wide, TARGET).x > rect(&wide, "Slot_ScrollbarScrollRect::Label").x);
    assert_eq!(hit(&wide, TARGET), TARGET);

    let target = inspector.app.world.get::<UiScrollbar>(inspector.bar).unwrap().scroll_rect.resolve(&inspector.app.world).unwrap();
    inspector.app.world.get_mut::<SceneName>(target).unwrap().0 = format!("{} NamedTarget", "VeryLongPath".repeat(10));
    let long = inspector.form(200.0);
    assert!(label(&long, "Slot_ScrollbarScrollRect::lbl").ends_with("NamedTarget #20"));
    assert!(reference_tip(&inspector.app.world, inspector.bar, TARGET).unwrap().contains(&"VeryLongPath".repeat(10)));

    inspector.app.world.get_mut::<UiScrollbar>(inspector.bar).unwrap().scroll_rect = Binding::Missing(57);
    let missing = inspector.form(200.0);
    assert_eq!(label(&missing, "Slot_ScrollbarScrollRect::lbl"), "Missing(#57)");
    let diagnostic = label(&missing, "Slot_ScrollbarScrollRect::Diagnostic");
    assert!(diagnostic.lines().count() > 1 && diagnostic.contains("#57") && diagnostic.contains("Clear."));
    assert_eq!(rect(&missing, "Slot_ScrollbarScrollRect::Diagnostic").height, diagnostic.lines().count() as f32 * 16.0);
    assert_ne!(hit(&missing, LOCATE), LOCATE);
    assert_eq!(hit(&missing, CLEAR), CLEAR);
}

#[test]
fn hovered_scrollbar_reference_tooltip_leaves_neighboring_buttons_clickable() {
    let mut inspector = Inspector::new();
    inspector.state.hovered = HANDLE.into();
    let mut tree = inspector.form(200.0);
    let root = tree.root().unwrap();
    assert!(crate::inspector_canvas_controls::attach_tooltip(&mut tree, root, &inspector.app, &inspector.state, [200.0, 640.0]));
    tree.compute_layout(200.0, 640.0);

    assert!(label(&tree, "CanvasControls::Tooltip").ends_with("#41"));
    for id in ["Btn_ScrollbarHandlePing", "Btn_ScrollbarHandleClear"] {
        assert_eq!(hit(&tree, id), id);
    }
}

#[test]
fn frame_readouts_and_play_read_only_use_the_same_form() {
    let mut inspector = Inspector::new();
    let waiting = inspector.form(200.0);
    assert_eq!(label(&waiting, "Scrollbar::Progress"), "Progress —");
    let target = inspector.app.world.get::<UiScrollbar>(inspector.bar).unwrap().scroll_rect.resolve(&inspector.app.world).unwrap();
    inspector.app.world.get_mut::<ScrollRect>(target).unwrap().normalized_position[1] = 0.5;
    inspector.app.world.get_mut::<RectTransform>(inspector.content).unwrap().anchored_position[1] = 150.0;
    inspector.layout();
    let bound = inspector.form(200.0);
    assert_eq!(label(&bound, "Scrollbar::Mode"), "Bound");
    assert_eq!(label(&bound, "Scrollbar::Progress"), "Progress 50%");
    assert_eq!(label(&bound, "Scrollbar::HandleSize"), "Handle Size 25%");
    assert_eq!(label(&bound, "Scrollbar::Overflow"), "Overflow 300 px");
    assert!(!bound.iter().any(|(_, node)| matches!(node.name.as_str(), VALUE | SIZE)));

    inspector.state.is_playing = true;
    let playing = inspector.form(200.0);
    assert_eq!(hit(&playing, LOCATE), LOCATE);
    assert_eq!(hit(&playing, CHECK), CHECK);
    assert!(matches!(node(&playing, CHECK).kind, WidgetKind::Panel));
    for id in [AXIS, TARGET, CLEAR] { assert_ne!(hit(&playing, id), id); }
    assert_eq!(label(&playing, "Scrollbar::Progress"), "Progress 50%");

    let mut content = inspector.app.world.get_mut::<RectTransform>(inspector.content).unwrap();
    content.size_delta = [100.0, 100.0];
    content.anchored_position = [0.0, 0.0];
    inspector.layout();
    let fits = inspector.form(200.0);
    assert_eq!(label(&fits, "Scrollbar::Progress"), "Progress 0%");
    assert_eq!(label(&fits, "Scrollbar::HandleSize"), "Handle Size 100%");
    assert_eq!(label(&fits, "Scrollbar::NoOverflow"), "No overflow · Content fits");

    inspector.app.world.get_mut::<UiScrollbar>(inspector.bar).unwrap().scroll_rect = Binding::Unassigned;
    let independent_play = inspector.form(200.0);
    for id in [VALUE, SIZE] { assert_ne!(hit(&independent_play, id), id); }
    inspector.state.is_playing = false;
    let independent = inspector.form(200.0);
    assert_eq!(label(&independent, "Scrollbar::Mode"), "Independent");
    assert_eq!(label(&independent, "Input_ScrollbarValue::Value"), "0.25");
    assert_eq!(label(&independent, "Input_ScrollbarSize::Value"), "0.4");
    for id in [VALUE, SIZE] { assert_eq!(hit(&independent, id), id); }
}
