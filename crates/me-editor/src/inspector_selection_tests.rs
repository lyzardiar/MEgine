use super::*;
use me_scene::SceneName;

impl Probe {
    fn hierarchy(width: f32) -> (Self, [Entity; 5]) {
        let mut p = Self::new(width, "HeroSphere", None);
        let DockNode::Split { first, .. } = &mut p.state.dock.main else { panic!() };
        **first = DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 };
        p.state.hierarchy_search = "Pick Test".into();
        let items = std::array::from_fn(|i| p.object(&format!("Pick Test {i}")));
        p.tree();
        assert_eq!(*p.state.visible_hier_order.borrow(), items);
        (p, items)
    }

    fn pick(&mut self, entity: Entity, modifiers: ModifiersState) {
        let tree = self.tree();
        let id = format!("EntityRow_{}", entity.to_bits());
        self.input.modifiers = modifiers;
        self.click_point(&tree, center(rect(&tree, &id)), &id);
        self.input.modifiers = ModifiersState::empty();
    }
}

#[test]
fn hierarchy_toggle_extend_shrink_and_filtered_select_all() {
    let (mut p, items @ [a, b, c, d, e]) = Probe::hierarchy(320.0);
    p.pick(c, ModifiersState::empty());
    p.pick(a, ModifiersState::SHIFT);
    assert_eq!(p.state.selected_entities(), &[c, b, a]);
    assert_eq!(p.state.selected, Some(a));
    p.key(KeyCode::ArrowDown, ModifiersState::SHIFT, None);
    assert_eq!(p.state.selected_entities(), &[c, b]);
    p.pick(e, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[c, b, e]);
    p.pick(d, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert_eq!(p.state.selected_entities(), &[c, b, e, d]);
    p.pick(b, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[c, e, d]);
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    assert_eq!(p.state.selected_entities(), &items);
    assert_eq!(p.state.selected, Some(e));
    let tree = p.tree();
    for item in items {
        assert_eq!(node(&tree, &format!("EntityRow_{}", item.to_bits())).style.fill_color, pk::SEL);
    }
    p.pick(e, ModifiersState::empty());
    assert_eq!(p.state.selected_entities(), &[e]);
    p.pick(e, ModifiersState::CONTROL);
    assert_eq!(p.state.selected_entities(), &[]);
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
}

#[test]
fn hierarchy_lock_and_play_restore_both_selections_without_stale_handles() {
    let (mut p, [a, b, c, d, _]) = Probe::hierarchy(320.0);
    p.pick(a, ModifiersState::empty());
    p.pick(b, ModifiersState::CONTROL);
    p.click("InspLockBtn");
    p.pick(c, ModifiersState::empty());
    p.pick(d, ModifiersState::SHIFT);
    assert_eq!(p.state.inspected_entities(), &[a, b]);
    assert_eq!(p.state.selected_entities(), &[c, d]);
    p.state.enter_play_mode(&mut p.app);
    assert!(p.state.is_playing);
    p.state.select_entity(None, &p.app);
    p.state.exit_play_mode(&mut p.app);
    let names = |entities: &[Entity]| entities.iter().map(|&e| p.app.world.get::<SceneName>(e).unwrap().0.clone()).collect::<Vec<_>>();
    assert_eq!(names(p.state.inspected_entities()), ["Pick Test 0", "Pick Test 1"]);
    assert_eq!(names(p.state.selected_entities()), ["Pick Test 2", "Pick Test 3"]);
    p.click("InspLockBtn");
    assert_eq!(p.state.inspected_entities(), p.state.selected_entities());
    let first = p.state.selected_entities()[0];
    p.app.world.despawn(p.state.selected.unwrap());
    p.state.sync_after_scene_edit(&mut p.app);
    assert_eq!(p.state.selected_entities(), &[first]);
    assert_eq!(p.state.selected, Some(first));
}
