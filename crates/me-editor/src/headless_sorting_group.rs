//! Runs Hierarchy acceptance against the production UI tree and input router.
use crate::{controls::{EditorInputController, hover_name}, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SiblingIndex, WorldTransform};
use me_render::{SortingGroup, SpriteRenderer};
use me_scene::{SceneName, transaction::TransactionLog};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    if !args.iter().any(|flag| flag == "--verify-sprite-sorting-group-hierarchy") { return false; }
    assert!(args.iter().any(|flag| flag == "--nographics"), "--verify-sprite-sorting-group-hierarchy requires --nographics");
    verify();
    println!("SortingGroupHierarchy PASS (WT-01D, WT-02, WT-03, WT-04, WT-05A, WT-07)");
    true
}

struct Verification {
    app: App,
    state: EditorState,
    input: EditorInputController,
    width: f32,
}

impl Verification {
    fn new() -> Self {
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        state.active_scene_name = "SortingGroupHierarchy".into();
        Self { app: crate::build_editor_shell_app(true), state, input: EditorInputController::default(), width: 344.0 }
    }

    fn spawn(&mut self, name: &str, parent: Option<Entity>, x: f32, order: Option<i32>) -> Entity {
        let mut e = self.app.world.spawn((SceneName(name.into()), LocalTransform { translation: [x, 0.0, 0.0], ..Default::default() }, WorldTransform::IDENTITY));
        if let Some(parent) = parent { e.insert(ParentEntity(parent)); }
        if let Some(order_in_layer) = order { e.insert(SpriteRenderer { sorting_layer: "Gameplay".into(), order_in_layer, ..Default::default() }); }
        e.id()
    }

    fn group(&mut self, name: &str, parent: Option<Entity>, x: f32, order_in_layer: i32) -> Entity {
        let entity = self.spawn(name, parent, x, None);
        self.app.world.entity_mut(entity).insert(SortingGroup { sorting_layer: "Gameplay".into(), order_in_layer, ..Default::default() });
        entity
    }

    fn tree(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        tree.set_root(root);
        let panel = crate::panels::build_hierarchy_pane(&mut tree, &mut self.app, &self.state, self.width, 560.0);
        tree.add_child(root, panel);
        tree.compute_layout(880.0, 640.0);
        if crate::hierarchy_reparent::overlay(&mut tree, root, &self.state, &self.app, [880.0, 640.0])
            || crate::hierarchy_reparent::attach_tooltip(&mut tree, root, &self.app, &self.state, [880.0, 640.0])
        { tree.compute_layout(880.0, 640.0); }
        tree
    }

    fn cursor(&mut self, [x, y]: [f32; 2]) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        self.state.hovered = hover_name(&tree, x, y);
    }

    fn button(&mut self, action: ElementState) {
        let tree = self.tree();
        self.input.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, entity: Entity) {
        let position = point(rect(&self.tree(), &id(entity, "::lbl")), 0.5);
        self.cursor(position);
        self.button(ElementState::Pressed);
        self.button(ElementState::Released);
        assert_eq!(self.state.selected, Some(entity));
    }

    fn drag_to(&mut self, source: Entity, target: &str, fraction: f32) -> UiTree {
        let from = point(rect(&self.tree(), &id(source, "::lbl")), 0.5);
        let to = point(rect(&self.tree(), target), fraction);
        self.cursor(from);
        self.button(ElementState::Pressed);
        self.cursor(to);
        self.tree()
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL); }
    fn redo(&mut self) { self.key(KeyCode::KeyY, ModifiersState::CONTROL); }
    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }
    fn parent(&self, e: Entity) -> Option<Entity> { self.app.world.get::<ParentEntity>(e).map(|p| p.0) }
    fn local(&self, e: Entity) -> LocalTransform { *self.app.world.get::<LocalTransform>(e).unwrap() }
    fn world_x(&self, e: Entity) -> f32 { self.app.world.get::<WorldTransform>(e).unwrap().to_mat4().w_axis.x }
    fn order(&self, e: Entity) -> u32 { self.app.world.get::<HierarchyOrder>(e).unwrap().0 }
    fn entity(&mut self, name: &str) -> Entity {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find_map(|(e, n)| (n.0 == name).then_some(e)).expect(name)
    }
}

fn id(entity: Entity, suffix: &str) -> String { format!("EntityRow_{}{suffix}", entity.to_bits()) }
fn point(rect: UiRect, y: f32) -> [f32; 2] { [rect.x + rect.width / 2.0, rect.y + rect.height * y] }
fn rect(tree: &UiTree, id: &str) -> UiRect { crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }
fn node<'a>(tree: &'a UiTree, id: &str) -> &'a me_ui::UiNode { tree.iter().find(|(_, n)| n.name == id).unwrap_or_else(|| panic!("missing {id}")).1 }
fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let WidgetKind::Label { text, .. } = &node(tree, id).kind else { panic!("{id} is not a label") };
    text
}

fn verify() {
    let mut v = Verification::new();
    let hero = v.group("HeroGroup", None, 1.0, 0);
    let twin_a = v.spawn("TwinA", Some(hero), 0.0, Some(5));
    let twin_b = v.spawn("TwinB", Some(hero), 0.0, Some(5));
    let weapon = v.group("WeaponGroup", Some(hero), 0.0, 1);
    let gem = v.group("GemSubGroup", Some(weapon), 0.0, -5);
    let spark = v.spawn("GemSpark", Some(gem), 0.0, Some(6));
    let outer = v.spawn("OuterCloak", Some(hero), 0.0, Some(7));
    let loose = v.spawn("LooseRaw", None, 0.0, Some(1));
    let mid_a = v.group("MidA", None, 0.0, 0);
    let mid_b = v.group("MidB", None, 0.0, 0);
    v.app.world.entity_mut(hero).insert(SortingGroup { sorting_layer: "Background".into(), ..Default::default() });
    v.app.tick_edit_only();

    let tree = v.tree();
    assert_eq!(node(&tree, &id(weapon, "::sg_badge")).style.border_color, pk::INFO);
    assert_eq!(node(&tree, &id(spark, "::rail_1")).style.fill_color, pk::IC_IMAGE);
    assert_eq!(node(&tree, &id(spark, "::rail_2")).style.fill_color, pk::INFO);
    assert_eq!(node(&tree, &id(spark, "::rail_3")).style.fill_color, pk::IC_MESH);
    v.app.world.get_mut::<SortingGroup>(weapon).unwrap().sort_at_root = true;
    let tree = v.tree();
    assert_eq!(rect(&tree, &id(weapon, "::rail_escape_anchor")).width, 6.0);
    assert_eq!(node(&tree, &id(weapon, "::sg_badge")).style.border_color, pk::IC_LIGHT);
    assert!(crate::workspace::find_rect(&tree, &id(spark, "::rail_1")).is_none());
    assert_eq!(rect(&tree, &id(spark, "::rail_ref_1")).width, 2.0);
    assert_eq!(node(&tree, &id(spark, "::rail_2")).style.fill_color, pk::IC_LIGHT);
    assert_eq!(node(&tree, &id(outer, "::rail_1")).style.fill_color, pk::IC_IMAGE);
    println!("WT-02 PASS local rails, escape anchor, outer rail resumes");

    v.app.world.get_mut::<SortingGroup>(weapon).unwrap().enabled = false;
    let tree = v.tree();
    assert_eq!(node(&tree, &id(weapon, "::sg_badge::strike")).style.height, Some(1.0));
    assert_eq!(node(&tree, &id(spark, "::rail_2::0")).style.corner_radius, 0.0);
    assert_eq!(node(&tree, &id(spark, "::lbl")).style.text_color, pk::TEXT);
    v.app.world.entity_mut(hero).insert(SceneActive(false));
    let tree = v.tree();
    assert_eq!(node(&tree, &id(spark, "::lbl")).style.text_color, pk::MUTED);
    v.app.world.entity_mut(hero).remove::<SceneActive>();
    v.app.world.get_mut::<SortingGroup>(weapon).unwrap().enabled = true;
    println!("WT-04 PASS disabled pass-through stays bright, inactive descendants dim");

    let pose = v.world_x(loose);
    let local = v.local(loose);
    let tree = v.drag_to(loose, &id(hero, ""), 0.5);
    assert!(label(&tree, "HierDragOverlay::PreviewBubble").contains("Move into HeroGroup (Background:0)"));
    v.button(ElementState::Released);
    assert_eq!(v.parent(loose), Some(hero));
    assert!((v.world_x(loose) - pose).abs() <= 1e-6);
    assert_eq!(v.local(loose).translation[0], -1.0);
    assert_eq!(v.history(), (1, 0));
    v.undo();
    assert_eq!(v.parent(loose), None);
    assert_eq!(v.local(loose).translation, local.translation);
    v.redo();
    assert_eq!(v.parent(loose), Some(hero));
    v.drag_to(loose, "HierSceneRoot", 0.5);
    v.button(ElementState::Released);
    assert_eq!(v.parent(loose), None);
    assert!((v.world_x(loose) - pose).abs() <= 1e-6);
    v.undo();
    assert_eq!(v.parent(loose), Some(hero));
    v.drag_to(twin_a, &id(mid_a, ""), 0.5);
    let before = v.world_x(twin_a);
    v.button(ElementState::Released);
    assert_eq!(v.parent(twin_a), Some(mid_a));
    assert!((v.world_x(twin_a) - before).abs() <= 1e-6);
    v.undo();
    let history = v.history();
    v.state.scene_dirty = false;
    for fraction in [0.1, 0.5, 0.9] {
        let tree = v.drag_to(hero, &id(twin_a, ""), fraction);
        assert_eq!(node(&tree, "HierDragOverlay::wrap").style.border_color, pk::ERR);
        assert!(v.state.hier_drop_invalid);
        assert!(label(&tree, "HierDragOverlay::PreviewBubble").contains("Invalid Parent"));
        v.button(ElementState::Released);
        assert_eq!(v.history(), history);
        assert!(!v.state.scene_dirty);
    }
    println!("WT-03 PASS root/in/out/cross placement, world delta <= 1e-6, undo/redo, invalid drops in all zones");

    v.click(twin_b);
    let tree = v.tree();
    assert_eq!(label(&tree, &id(twin_a, "::tie_rank")), "#1/2 ↓");
    assert_eq!(label(&tree, &id(twin_b, "::tie_rank")), "#2/2 ↑");
    let before = v.local(twin_b);
    v.key(KeyCode::ArrowUp, ModifiersState::ALT);
    assert!(v.order(twin_b) < v.order(twin_a));
    assert_eq!(v.parent(twin_b), Some(hero));
    let after = v.local(twin_b);
    assert_eq!(after.translation.map(f32::to_bits), before.translation.map(f32::to_bits));
    assert_eq!(after.rotation.map(f32::to_bits), before.rotation.map(f32::to_bits));
    assert_eq!(after.scale.map(f32::to_bits), before.scale.map(f32::to_bits));
    v.undo();
    assert!(v.order(twin_a) < v.order(twin_b));
    v.click(twin_a);
    let history = v.history();
    v.state.scene_dirty = false;
    v.key(KeyCode::ArrowUp, ModifiersState::ALT);
    assert_eq!(v.history(), history);
    assert!(!v.state.scene_dirty);
    let tree = v.drag_to(mid_b, &id(mid_a, ""), 0.1);
    assert_eq!(node(&tree, "HierDragOverlay::line").style.corner_radius, 0.0);
    v.button(ElementState::Released);
    assert!(v.order(mid_b) < v.order(mid_a));
    v.undo();
    assert!(v.order(mid_a) < v.order(mid_b));
    v.click(twin_b);
    let history = v.history();
    v.key(KeyCode::ArrowUp, ModifiersState::CONTROL | ModifiersState::ALT);
    assert_eq!(v.state.selected, Some(hero));
    assert_eq!(v.history(), history);
    v.click(spark);
    v.state.focus_panel = FocusPanel::Scene;
    v.key(KeyCode::ArrowUp, ModifiersState::ALT);
    assert_eq!(v.state.selected, Some(gem));
    assert_eq!(v.history(), history);
    println!("WT-05A PASS leaf and container tie rank reversal, bit-exact TRS, both shortcut scopes");

    v.width = 160.0;
    let tree = v.tree();
    let row = rect(&tree, &id(gem, ""));
    let label = rect(&tree, &id(gem, "::lbl"));
    let badge = rect(&tree, &id(gem, "::sg_badge"));
    assert!(label.width >= 70.0, "three-level label width {}", label.width);
    assert_eq!(badge.width, 16.0);
    assert!(badge.x + badge.width <= row.x + row.width + 0.001);
    assert!(row.height >= 22.0);
    let p = point(badge, 0.5);
    assert_eq!(hover_name(&tree, p[0], p[1]), id(gem, ""));
    assert_eq!(node(&tree, &id(weapon, "::sg_badge::esc")).style.corner_radius, 0.0);
    v.state.hierarchy_search = "t:Group2D".into();
    let tree = v.tree();
    assert!(crate::workspace::find_rect(&tree, &id(gem, "")).is_some());
    assert!(crate::workspace::find_rect(&tree, &id(spark, "")).is_none());
    v.state.hierarchy_search.clear();
    let dirty = v.state.scene_dirty;
    let mut temp_world = me_ecs::World::new();
    temp_world.spawn((me_ecs::LocalTransform::IDENTITY, SceneName("LegacyNode".into())));
    let roundtrip = me_scene::capture_scene_document(&mut temp_world, "SortingGroupRoundtrip");
    let archive_path = std::env::temp_dir().join(format!("me_sorting_group_v114_{}.mscene.bin", std::process::id()));
    me_scene::format::save_scene_bin(&archive_path, &roundtrip).expect("save current binary");
    let scene = me_scene::format::load_scene_bin(&archive_path).expect("open current binary");
    let _ = std::fs::remove_file(&archive_path);
    assert_eq!(scene.schema_version, me_scene::SCENE_SCHEMA_VERSION);
    assert!(!scene.entities.is_empty() && scene.entities.iter().all(|record| record.sorting_group.is_none()));
    assert_eq!(v.state.scene_dirty, dirty);
    println!("WT-07 PASS current v{} defaults, 160 px, label {:.1} px, badge center bubbles, type search", me_scene::SCENE_SCHEMA_VERSION, label.width);

    v.width = 344.0;
    v.click(hero);
    let before = v.history().0;
    let sprite_count = |app: &App| app.world.resource::<me_render::ExtractedScene>().sprites.len();
    let sprites_before = sprite_count(&v.app);
    assert!(sprites_before > 0);
    let recorded = *v.app.world.get::<SiblingIndex>(twin_b).unwrap_or(&SiblingIndex(0));
    v.key(KeyCode::Delete, ModifiersState::empty());
    assert_eq!(v.history().0, before + 1);
    for gone in [hero, twin_a, twin_b, weapon, gem, spark, outer, loose] { assert!(v.app.world.get_entity(gone).is_err()); }
    assert!(v.app.world.get_entity(mid_a).is_ok());
    assert_eq!(sprite_count(&v.app), 0);
    v.undo();
    assert_eq!(v.history().0, before);
    assert_eq!(sprite_count(&v.app), sprites_before);
    let hero = v.entity("HeroGroup");
    let restored_twin = v.entity("TwinB");
    let weapon = v.entity("WeaponGroup");
    let gem = v.entity("GemSubGroup");
    let spark = v.entity("GemSpark");
    assert_eq!(v.parent(restored_twin), Some(hero));
    assert_eq!(v.parent(gem), Some(weapon));
    assert_eq!(v.parent(spark), Some(gem));
    assert_eq!(*v.app.world.get::<SiblingIndex>(restored_twin).unwrap_or(&SiblingIndex(0)), recorded);
    assert!(v.app.world.get::<SortingGroup>(weapon).unwrap().sort_at_root);
    assert_eq!(v.app.world.get::<SpriteRenderer>(spark).unwrap().order_in_layer, 6);
    println!("WT-01D PASS subtree deleted together, one Ctrl+Z restores parent links and components");
}
