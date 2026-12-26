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

    pub(crate) fn extend_range(&mut self, order: &[Entity], target: Entity, additive: bool) -> bool {
        let index = |e| order.iter().position(|&row| row == e);
        let Some(end) = index(target) else { return false; };
        let start = self.anchor.and_then(index).or_else(|| self.active().and_then(index)).unwrap_or(end);
        self.anchor = Some(order[start]);
        if additive {
            let in_range: HashSet<_> = order[start.min(end)..=start.max(end)].iter().copied().collect();
            self.members.retain(|e| !in_range.contains(e));
        } else { self.members.clear(); }
        if start <= end { self.members.extend_from_slice(&order[start..=end]); }
        else { self.members.extend(order[end..=start].iter().rev().copied()); }
        true
    }

    fn remap(&mut self, ids: &HashMap<u64, Entity>) {
        let map = |entity: Entity| ids.get(&entity.to_bits()).copied();
        self.members = self.members.iter().copied().filter_map(map).collect();
        self.anchor = self.anchor.and_then(map).or_else(|| self.active());
    }

    fn rebind(&mut self, ids: &HashMap<u64, Entity>) {
        for e in self.members.iter_mut().chain(&mut self.anchor) {
            if let Some(&restored) = ids.get(&e.to_bits()) { *e = restored; }
        }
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
    history: HashMap<u64, [Selection; 2]>,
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
        self.rebind_history_objects(ids);
        self.selections.before_play.remap(ids);
        if self.selections.locked.active() != self.locked_entity { self.selections.locked = Selection::single(self.locked_entity); }
        self.selections.locked.remap(ids);
        self.locked_entity = self.selections.locked.active();
    }

    pub(crate) fn remember_hierarchy_selection(&mut self, app: &App, before: Selection) {
        if self.is_playing { return; }
        let log = app.world.resource::<me_scene::TransactionLog>();
        let Some(id) = log.undo_ids().next_back() else { return; };
        let live: HashSet<_> = log.undo_ids().collect();
        self.selections.history.retain(|id, _| live.contains(id));
        self.selections.history.insert(id, [before, self.capture_selection()]);
    }

    fn rebind_history_objects(&mut self, ids: &HashMap<u64, Entity>) {
        if ids.is_empty() { return; }
        if let Some(clipboard) = &mut self.copied_entity { clipboard.rebind_scene_entities(ids); }
        for selection in self.selections.history.values_mut().flatten() { selection.rebind(ids); }
    }

    pub(crate) fn history_selection(&mut self, app: &App, change: &me_scene::transaction::HistoryChange, redo: bool) -> Option<Selection> {
        if self.is_playing { return None; }
        // A user who switched to a referencing component must keep inspecting it through Undo and Redo.
        let follow = self.selections.history.get(&change.id).is_some_and(|pair| pair[usize::from(!redo)].entities() == self.selected_entities());
        self.rebind_history_objects(&change.remapped);
        if !follow { return None; }
        let mut selection = self.selections.history.get(&change.id)?[usize::from(redo)].clone();
        selection.prune(app);
        Some(selection)
    }

    pub(crate) fn pick_object(&mut self, app: &mut App, entity: Option<Entity>, panel: FocusPanel, ctrl: bool, shift: bool) {
        if !ctrl && !shift { return audio::actions::select(self, app, entity, panel); }
        let Some(target) = entity.filter(|&e| app.world.get_entity(e).is_ok()) else { return; };
        let mut next = self.capture_selection();
        if shift && panel == FocusPanel::Hierarchy {
            if !next.extend_range(&self.visible_hier_order.borrow(), target, ctrl) { return; }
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
