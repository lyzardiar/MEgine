use crate::state::{EditorState, FocusPanel, audio};
use me_app::App;
use me_ecs::Entity;
use std::collections::{HashMap, HashSet};

/// The last member is the active GameObject. The range anchor stays fixed while extending.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Selection {
    members: Vec<Entity>,
    anchor: Option<Entity>,
}

impl Selection {
    pub fn single(entity: Option<Entity>) -> Self { Self { members: entity.into_iter().collect(), anchor: entity } }
    pub fn active(&self) -> Option<Entity> { self.members.last().copied() }
    pub fn entities(&self) -> &[Entity] { &self.members }

    pub fn group(members: Vec<Entity>) -> Self { Self { anchor: members.last().copied(), members } }

    fn remap(&mut self, ids: &HashMap<u64, Entity>) {
        let map = |entity: Entity| ids.get(&entity.to_bits()).copied();
        self.members = self.members.iter().copied().filter_map(map).collect();
        self.anchor = self.anchor.and_then(map).or_else(|| self.active());
    }

    fn prune(&mut self, app: &App) {
        self.members.retain(|&e| app.world.get_entity(e).is_ok());
        if self.anchor.is_some_and(|e| app.world.get_entity(e).is_err()) { self.anchor = self.active(); }
    }
}

#[derive(Default)]
pub(crate) struct Selections {
    pub current: Selection,
    pub locked: Selection,
    pub before_play: Selection,
}

impl EditorState {
    pub(crate) fn selected_entities(&self) -> &[Entity] {
        if self.selections.current.active() == self.selected { self.selections.current.entities() } else { self.selected.as_slice() }
    }

    pub(crate) fn inspected_entities(&self) -> &[Entity] {
        if self.inspector_locked && self.locked_entity.is_some() {
            if self.selections.locked.active() == self.locked_entity { self.selections.locked.entities() } else { self.locked_entity.as_slice() }
        } else { self.selected_entities() }
    }

    pub(crate) fn capture_selection(&self) -> Selection {
        if self.selections.current.active() == self.selected { self.selections.current.clone() } else { Selection::single(self.selected) }
    }

    pub(crate) fn prune_selection(&mut self, app: &App) {
        if self.selections.current.active() != self.selected { self.selections.current = Selection::single(self.selected); }
        self.selections.current.prune(app);
        self.selected = self.selections.current.active();
        if self.selections.locked.active() != self.locked_entity { self.selections.locked = Selection::single(self.locked_entity); }
        self.selections.locked.prune(app);
        self.locked_entity = self.selections.locked.active();
    }

    pub(crate) fn remap_groups(&mut self, ids: &HashMap<u64, Entity>) {
        self.selections.before_play.remap(ids);
        if self.selections.locked.active() != self.locked_entity { self.selections.locked = Selection::single(self.locked_entity); }
        self.selections.locked.remap(ids);
        self.locked_entity = self.selections.locked.active();
    }

    pub(crate) fn pick_object(&mut self, app: &mut App, entity: Option<Entity>, panel: FocusPanel, ctrl: bool, shift: bool) {
        if !ctrl && !shift { return audio::actions::select(self, app, entity, panel); }
        let Some(target) = entity.filter(|&e| app.world.get_entity(e).is_ok()) else { return; };
        let mut next = self.capture_selection();
        if shift && panel == FocusPanel::Hierarchy {
            let order = self.visible_hier_order.borrow();
            let index = |e| order.iter().position(|&row| row == e);
            let Some(end) = index(target) else { return; };
            let start = next.anchor.and_then(index).or_else(|| next.active().and_then(index)).unwrap_or(end);
            next.anchor = Some(order[start]);
            if ctrl {
                let in_range: HashSet<_> = order[start.min(end)..=start.max(end)].iter().copied().collect();
                next.members.retain(|e| !in_range.contains(e));
            } else { next.members.clear(); }
            if start <= end { next.members.extend_from_slice(&order[start..=end]); }
            else { next.members.extend(order[end..=start].iter().rev().copied()); }
        } else {
            if let Some(index) = next.members.iter().position(|&e| e == target) {
                next.members.remove(index);
            } else { next.members.push(target); }
            next.anchor = next.active();
        }
        next.prune(app);
        audio::actions::select_group(self, app, next, panel);
    }

    pub(crate) fn select_visible(&mut self, app: &mut App) {
        let mut selection = Selection::group(self.visible_hier_order.borrow().clone());
        selection.prune(app);
        if selection.active().is_some() { audio::actions::select_group(self, app, selection, FocusPanel::Hierarchy); }
    }
}
