//! The existing single selection remains the primary handle. A group is always ordered,
//! unique, and ends in that primary handle. Never infer a group from raw ECS indices.
use crate::state::{EditorState, FocusPanel, audio};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_render::GizmoMode;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::HashSet;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Selection {
    members: Vec<Entity>,
    anchor: Option<Entity>,
}

fn live(app: &App, entity: Entity) -> bool {
    (app.world.get::<LocalTransform>(entity).is_some() || app.world.get::<me_ecs::tilemap::Tilemap>(entity).is_some())
        && app.world.get::<me_scene::TransientSceneEntity>(entity).is_none()
}

pub(crate) fn single_target(id: &str) -> bool {
    id.starts_with("AddComp_") || id.starts_with("HierPrefab") || matches!(id,
        "HierCutBtn" | "HierCopyBtn" | "HierPasteBtn" | "HierPasteChildBtn" | "HierCopyPathBtn"
        | "HierDupBtn" | "HierDelBtn" | "HierRenameBtn" | "HierSelectChildrenBtn"
        | "HierMoveUpBtn" | "HierMoveDownBtn" | "HierToggleVisibility" | "HierTogglePicking"
        | "CreateParentBtn" | "CreateChildBtn" | "SavePrefabBtn" | "CreateAudioBtn" | "UnparentBtn"
        | "ToggleActiveBtn" | "AlignWithViewBtn" | "MoveToViewBtn" | "SceneCtx_MoveHere"
        | "SceneCtx_DuplicateHit" | "SceneCtx_DeleteHit")
}

pub(crate) fn disable_single_targets(entries: &mut [crate::menu_engine::MenuEntry]) {
    use crate::menu_engine::MenuEntry;
    for entry in entries {
        match entry {
            MenuEntry::Item { id, enabled, .. } if single_target(id) => *enabled = false,
            MenuEntry::Submenu { children, .. } => disable_single_targets(children),
            _ => {}
        }
    }
}

impl EditorState {
    pub(crate) fn selected_entities(&self) -> &[Entity] {
        let members = &self.entity_selection.members;
        if members.len() > 1 && self.selected == members.last().copied() { members } else { &[] }
    }

    pub(crate) fn multi_selected(&self) -> bool { !self.selected_entities().is_empty() }

    pub(crate) fn entity_selected(&self, entity: Entity) -> bool {
        self.selected == Some(entity) || self.selected_entities().contains(&entity)
    }

    pub(crate) fn block_single_entity_action(&mut self) -> bool {
        if !self.multi_selected() { return false; }
        self.status_message = "Select a single GameObject for this command.".into();
        true
    }

    pub(crate) fn reconcile_entity_selection(&mut self, app: &App) {
        if self.entity_selection.members.is_empty() { return; }
        if !self.multi_selected() {
            self.entity_selection = Default::default();
            return;
        }
        // A new document, another editing context, or a destroyed member invalidates the
        // whole gesture. Never silently turn the remainder into a destructive single action.
        if !matches!(self.focus_panel, FocusPanel::Scene | FocusPanel::Hierarchy | FocusPanel::Inspector)
            || self.selected_entities().iter().any(|&e| !live(app, e))
        {
            self.select_entity(None, app);
        }
    }

    pub(crate) fn selected_roots(&self, app: &App) -> Result<Vec<Entity>, &'static str> {
        if !self.multi_selected() { return Err("Select multiple GameObjects."); }
        if self.is_playing || self.is_paused || self.script_debug.paused.is_some() {
            return Err("Stop Play before moving multiple GameObjects.");
        }
        let selected: HashSet<_> = self.selected_entities().iter().copied().collect();
        let mut roots = Vec::new();
        let mut chain = HashSet::new();
        for &entity in self.selected_entities() {
            if !live(app, entity) || !self.scene_pickable(entity) || app.world.get::<LocalTransform>(entity).is_none() {
                return Err("A selected GameObject is missing, hidden or locked.");
            }
            chain.clear();
            chain.insert(entity);
            let mut node = entity;
            let mut covered = false;
            while let Some(&ParentEntity(parent)) = app.world.get::<ParentEntity>(node) {
                if !chain.insert(parent) || !live(app, parent) || app.world.get::<LocalTransform>(parent).is_none() {
                    return Err("A selected hierarchy has an invalid parent chain.");
                }
                covered |= selected.contains(&parent);
                node = parent;
            }
            if covered { continue; }
            if crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation") {
                return Err("Nested Prefab placement is locked in the scene.");
            }
            roots.push(entity);
        }
        Ok(roots)
    }

    pub fn step_hierarchy_selection(&mut self, delta: i32, app: &mut App) {
        let order = crate::panels::hierarchy_order::selectable(app, self);
        if order.is_empty() {
            return;
        }
        let next = match self.selected.and_then(|s| order.iter().position(|&e| e == s)) {
            Some(idx) => order[(idx as i32 + delta).clamp(0, order.len() as i32 - 1) as usize],
            None => order[0],
        };
        audio::actions::select(self, app, Some(next), FocusPanel::Hierarchy);
    }

    pub(crate) fn extend_hierarchy_step(&mut self, down: bool, app: &mut App) {
        let order = crate::panels::hierarchy_order::selectable(app, self);
        let index = self.selected.and_then(|sel| order.iter().position(|&e| e == sel))
            .map_or(0, |i| if down { i + 1 } else { i.saturating_sub(1) });
        let Some(&next) = order.get(index) else { return; };
        if self.is_playing {
            audio::actions::select(self, app, Some(next), FocusPanel::Hierarchy);
        } else {
            let selection = self.extend_selection(next, Some(&order), false);
            self.apply_extended_selection(app, selection, FocusPanel::Hierarchy);
        }
    }

    fn extend_selection(&self, hit: Entity, range_order: Option<&[Entity]>, ctrl: bool) -> Selection {
        let mut members = self.selected_entities().to_vec();
        if members.is_empty() { members.extend(self.selected); }
        let mut anchor = Some(hit);
        if let Some(order) = range_order {
            let start = self.entity_selection.anchor.or(self.selected)
                .and_then(|first| order.iter().position(|&e| e == first));
            let end = order.iter().position(|&e| e == hit);
            if let (Some(start), Some(end)) = (start, end) {
                anchor = Some(order[start]);
                let range = &order[start.min(end)..=start.max(end)];
                if ctrl {
                    let covered: HashSet<_> = range.iter().copied().collect();
                    members.retain(|e| !covered.contains(e));
                } else {
                    members.clear();
                }
                if start <= end { members.extend_from_slice(range); }
                else { members.extend(range.iter().rev().copied()); }
            } else {
                // A filtered or collapsed anchor has no position in the current visible list.
                members = vec![hit];
            }
        } else if let Some(pos) = members.iter().position(|&e| e == hit) {
            members.remove(pos);
            if ctrl { anchor = members.last().copied(); } else { members.push(hit); }
        } else {
            members.push(hit);
        }
        Selection { members, anchor }
    }

    fn install_selection(&mut self, selection: Selection) {
        if self.selected != selection.members.last().copied() || selection.members.len() < 2 { return; }
        self.entity_selection = selection;
        self.set_rect_tool(false);
        if self.gizmo_mode != GizmoMode::View { self.gizmo_mode = GizmoMode::Translate; }
        self.status_message = format!("{} GameObjects selected", self.selected_entities().len());
    }

    #[cfg(test)]
    pub(crate) fn toggle_entity_selection(&mut self, hit: Entity, app: &App) {
        let selection = self.extend_selection(hit, None, true);
        self.select_entity(selection.members.last().copied(), app);
        self.install_selection(selection);
    }

    pub(crate) fn pick_entity(&mut self, app: &mut App, hit: Option<Entity>, panel: FocusPanel, ctrl: bool, shift: bool) {
        let Some(hit) = hit else {
            audio::actions::select(self, app, None, panel);
            return;
        };
        if !live(app, hit) || panel == FocusPanel::Scene && !self.scene_pickable(hit) { return; }
        self.pick_live_entity(app, hit, panel, ctrl, shift);
    }

    /// Sprite Masks keep their small recovery cross even when their source
    /// sprite is hidden or missing. Only the visible marker gets this exception.
    pub(crate) fn pick_mask_marker(&mut self, app: &mut App, hit: &crate::scene_sprite_mask_overlay::Pick, ctrl: bool, shift: bool) {
        if !hit.marker || !self.show_gizmos || self.tools.frame_dbg.frozen(0)
            || self.locked_entities.contains(&hit.entity.to_bits()) || !live(app, hit.entity)
            || app.world.get::<me_render::SpriteMask2D>(hit.entity).is_none() { return; }
        self.pick_live_entity(app, hit.entity, FocusPanel::Scene, ctrl, shift);
    }

    fn pick_live_entity(&mut self, app: &mut App, hit: Entity, panel: FocusPanel, ctrl: bool, shift: bool) {
        if !ctrl && !shift || self.is_playing {
            audio::actions::select(self, app, Some(hit), panel);
            return;
        }
        let selection = {
            let order = self.visible_hier_order.borrow();
            let range_order = (shift && panel == FocusPanel::Hierarchy).then_some(order.as_slice());
            self.extend_selection(hit, range_order, ctrl)
        };
        self.apply_extended_selection(app, selection, panel);
    }

    fn apply_extended_selection(&mut self, app: &mut App, selection: Selection, panel: FocusPanel) {
        if selection.members.iter().any(|&e| !live(app, e)) {
            self.reconcile_entity_selection(app);
            return;
        }
        let primary = selection.members.last().copied();
        audio::actions::select(self, app, primary, panel);
        if self.audio.deferred.is_some() { return; }
        self.install_selection(selection);
        if panel == FocusPanel::Scene { self.script_ui.reveal_hierarchy.set(primary); }
    }
}

pub(crate) fn draw_markers(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [w, h]: [f32; 2]) {
    use crate::theme_ext::pk;
    if state.tools.frame_dbg.frozen(0) || w < 12.0 || h < 12.0 { return; }
    let camera = state.build_scene_camera(w / h);
    let matrix = camera.proj * camera.view;
    for &entity in state.selected_entities() {
        if !state.scene_pickable(entity) || !EditorState::is_entity_active(app, entity) { continue; }
        let Some(world) = app.world.get::<me_ecs::WorldTransform>(entity) else { continue };
        let clip = matrix * world.translation().extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) { continue; }
        let x = (clip.x / clip.w + 1.0) * w * 0.5;
        let y = (1.0 - clip.y / clip.w) * h * 0.5;
        if !(5.0..=w - 5.0).contains(&x) || !(5.0..=h - 5.0).contains(&y) { continue; }
        let marker = tree.spawn(format!("scene_view::selection_{}", entity.to_bits()), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x - 5.0, y - 5.0]), width: Some(10.0), height: Some(10.0),
            border_width: 2.0, corner_radius: 5.0, hit_test_transparent: true,
            border_color: if state.selected == Some(entity) { pk::PINK } else { pk::HI },
            fill_color: pk::CLEAR, ..Default::default()
        });
        tree.add_child(parent, marker);
    }
}
