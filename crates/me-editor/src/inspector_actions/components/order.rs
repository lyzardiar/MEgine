//! Per-project Inspector presentation only. Never reorder ECS or serialized data.
use super::{CompKind, EditorState, MenuOwner, blocked, current_owner};
use crate::{
    menu_engine::{MenuEntry, item_ex},
    state::{FocusPanel, layout_file},
};
use me_app::App;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiTree};
use std::{cell::RefCell, path::Path};

const PATH: &str = "Library/EditorLayouts/inspector-order.ron";
const UP: &str = "CompCtx_MoveUp";
const DOWN: &str = "CompCtx_MoveDown";
const RESET: &str = "CompCtx_ResetInspectorOrder";

// Builder order. Header IDs are the persistent keys. Only move a known
// separator, header and optional body together. All other children are barriers,
// including Transform, Script slots, Canvas sections and nested custom panels.
const SECTIONS: &[(CompKind, &str, &str)] = &[
    (
        CompKind::MeshFilter,
        "Fold_MeshFilter",
        "InspMeshFilterBody",
    ),
    (CompKind::MeshRenderer, "Fold_Mesh", "InspMeshRendererBody"),
    (CompKind::Decal, "Fold_DecalProjector", "DecalProjectorBody"),
    (CompKind::Material, "Fold_Material", "InspMaterialBody"),
    (
        CompKind::DirectionalLight,
        "Fold_DirLight",
        "InspDirLightBody",
    ),
    (CompKind::PointLight, "Fold_PointLight", "InspPtLightBody"),
    (CompKind::SpotLight, "Fold_SpotLight", "InspSpotLightBody"),
    (CompKind::Camera, "Fold_Camera", "InspCamBody"),
    (CompKind::Light2D, "Fold_Light2D", "Light2dBody"),
    (
        CompKind::ShadowCaster2D,
        "Fold_ShadowCaster2D",
        "Shadow2dBody",
    ),
    (CompKind::NavLink3D, "Fold_NavLink3D", "NavLinkBody"),
    (CompKind::NavObstacle3D, "Fold_NavObstacle3D", "NavObstacleBody"),
    (
        CompKind::NavSurface3D,
        "Fold_NavSurface3D",
        "Fold_NavSurface3DBody",
    ),
    (
        CompKind::NavAgent3D,
        "Fold_NavAgent3D",
        "Fold_NavAgent3DBody",
    ),
    (CompKind::RigidBody, "Fold_RigidBody", "InspRbBody"),
    (CompKind::Collider, "Fold_Collider", "InspColBody"),
    (CompKind::CharacterController3D, crate::inspector_components::physics_3d::advanced::FOLD, crate::inspector_components::physics_3d::advanced::BODY),
    (CompKind::Timeline, "Fold_Timeline", "InspTlBody"),
    (CompKind::Animator, "Fold_Animator", "InspAnimBody"),
    (CompKind::AudioSource, "Fold_Audio", "InspAudioBody"),
    (
        CompKind::AudioListener,
        "Fold_AudioLst",
        "InspAudioListenerBody",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Row {
    key: usize,
    start: usize,
    end: usize,
    group: usize,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Layout {
    entity: Option<Entity>,
    rows: Vec<Row>,
}

pub(crate) struct State {
    priority: Vec<usize>,
    layout: RefCell<Layout>,
    menu: Layout,
    menu_id: u64,
}

fn defaults() -> Vec<usize> {
    (0..SECTIONS.len()).collect()
}

fn decode(text: &str) -> Option<Vec<usize>> {
    let keys: Vec<String> = ron::from_str(text).ok()?;
    if keys.is_empty() || keys.len() > SECTIONS.len() { return None; }
    let mut order = Vec::with_capacity(SECTIONS.len());
    for id in keys {
        let key = SECTIONS.iter().position(|s| s.1 == id)?;
        if order.contains(&key) {
            return None;
        }
        order.push(key);
    }
    // Backward-compatible: insert any newly added section keys missing from older layout files.
    for key in 0..SECTIONS.len() {
        if !order.contains(&key) {
            let insert_at = key
                .checked_sub(1)
                .and_then(|prev| order.iter().position(|&k| k == prev).map(|p| p + 1))
                .unwrap_or(order.len());
            order.insert(insert_at, key);
        }
    }
    Some(order)
}

impl State {
    pub(crate) fn load(root: &Path) -> Self {
        let priority = layout_file::read(root, PATH, 4096)
            .ok()
            .and_then(|s| decode(&s))
            .unwrap_or_else(defaults);
        Self {
            priority,
            layout: RefCell::default(),
            menu: Layout::default(),
            menu_id: 0,
        }
    }

    pub(crate) fn clear_layout(&self) {
        let mut view = self.layout.borrow_mut();
        view.entity = None;
        view.rows.clear();
    }

    pub(crate) fn same_barrier_group(&self, a: &str, b: &str) -> bool {
        let Some(ka) = SECTIONS.iter().position(|s| s.1 == a) else { return false; };
        let Some(kb) = SECTIONS.iter().position(|s| s.1 == b) else { return false; };
        let view = self.layout.borrow();
        let (Some(ra), Some(rb)) = (
            view.rows.iter().find(|r| r.key == ka),
            view.rows.iter().find(|r| r.key == kb),
        ) else {
            return false;
        };
        ra.group == rb.group
    }

    pub(crate) fn move_before(&mut self, root: &Path, trigger: &str, insert_before: Option<&str>) -> bool {
        let Some(moved_key) = SECTIONS.iter().position(|s| s.1 == trigger) else { return false; };
        let target_key = match insert_before {
            Some(before) => {
                if before == trigger { return false; }
                let Some(k) = SECTIONS.iter().position(|s| s.1 == before) else { return false; };
                Some(k)
            }
            None => None,
        };
        let mut next = self.priority.clone();
        let Some(from_idx) = next.iter().position(|&k| k == moved_key) else { return false; };
        let moved = next.remove(from_idx);
        let to_idx = match target_key {
            Some(k) => next.iter().position(|&x| x == k).unwrap_or(next.len()),
            None => next.len(),
        };
        if to_idx == from_idx { return false; }
        next.insert(to_idx, moved);
        #[cfg(test)]
        let skip_disk = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .ok()
            .is_some_and(|repo| root.canonicalize().ok().as_ref() == Some(&repo));
        #[cfg(not(test))]
        let skip_disk = false;
        if !skip_disk {
            let names: Vec<_> = next.iter().map(|&key| SECTIONS[key].1).collect();
            if let Ok(text) = ron::ser::to_string(&names) {
                let _ = layout_file::write(root, PATH, &text);
            }
        }
        self.priority = next;
        self.clear_layout();
        true
    }

    pub(super) fn begin_menu(&mut self) {
        self.menu.clone_from(self.layout.get_mut());
        self.menu_id = self.menu_id.wrapping_add(1);
    }

    pub(super) fn menu_id(&self) -> u64 {
        self.menu_id
    }

    fn custom(&self) -> bool {
        self.priority.iter().copied().ne(0..SECTIONS.len())
    }

    pub(crate) fn publish(
        &self,
        tree: &mut UiTree,
        content: UiNodeId,
        entity: Entity,
        state: &EditorState,
    ) {
        let mut view = self.layout.borrow_mut();
        let Some(parent) = tree.get(content) else {
            return;
        };
        let children = &parent.children;
        let name = |index: usize| {
            children
                .get(index)
                .and_then(|&id| tree.get(id))
                .map(|n| n.name.as_str())
        };
        let mut group = 0;
        for i in 1..children.len() {
            let Some(header) = name(i - 1).and_then(|s| s.strip_suffix("::top")) else {
                continue;
            };
            let Some(key) = SECTIONS.iter().position(|s| s.1 == header) else {
                continue;
            };
            if name(i) != Some(header) || view.rows.iter().any(|r| r.key == key) {
                return;
            }
            let start = i - 1;
            if view.rows.last().is_some_and(|prev| prev.end != start) {
                group += 1;
            }
            let end = i + 1 + usize::from(name(i + 1) == Some(SECTIONS[key].2));
            view.rows.push(Row {
                key,
                start,
                end,
                group,
            });
        }
        if self.custom() {
            let rank = |r: &Row| self.priority.iter().position(|k| *k == r.key).unwrap();
            let mut reordered = None;
            for run in view.rows.chunk_by_mut(|a, b| a.group == b.group) {
                if run.is_sorted_by_key(rank) {
                    continue;
                }
                let output = reordered.get_or_insert_with(|| children.clone());
                let mut pos = run[0].start;
                run.sort_unstable_by_key(rank);
                for span in run {
                    let next = pos + span.end - span.start;
                    output[pos..next].copy_from_slice(&children[span.start..span.end]);
                    pos = next;
                }
            }
            if let Some(output) = reordered {
                if !tree.reorder_children(content, &output) {
                    return;
                }
                // Audio builds its own Tab list in construction order.
                let pos = |kind| view.rows.iter().position(|row| SECTIONS[row.key].0 == kind);
                if let (Some(a), Some(b)) =
                    (pos(CompKind::AudioSource), pos(CompKind::AudioListener))
                    && b < a
                {
                    let mut focus = state.audio.focus_order.borrow_mut();
                    let index = |id: &str| focus.iter().position(|s| s == id);
                    if let (Some(i), Some(j), Some(k)) = (
                        index("Fold_Audio"),
                        index("Fold_AudioLst"),
                        index("Fold_AudioMixer"),
                    ) && i < j
                        && j < k
                    {
                        focus[i..k].rotate_left(j - i);
                    }
                }
            }
        }
        view.entity = Some(entity);
    }
}

pub(crate) fn is_command(id: &str) -> bool {
    matches!(id, UP | DOWN | RESET)
}

fn target(
    state: &EditorState,
    app: &App,
    id: &str,
) -> Result<Option<(usize, usize)>, &'static str> {
    let order = &state.inspector_order;
    let owner = current_owner(state, app).ok_or("Reopen menu")?;
    let reason = blocked(state, app, owner);
    if !reason.is_empty() {
        return Err(reason);
    }
    if order.menu.entity != Some(owner) || *order.layout.borrow() != order.menu {
        return Err("Reopen menu");
    }
    let kind = state.context_comp.ok_or("Reopen menu")?;
    if matches!(kind, CompKind::GraphicEffect(_) | CompKind::ScriptSlot(_)) {
        return Err("Fixed");
    }
    let rows = &order.menu.rows;
    if id == RESET {
        return if order.custom() {
            Ok(None)
        } else {
            Err("Default")
        };
    }
    let i = rows
        .iter()
        .position(|r| SECTIONS[r.key].0 == kind)
        .ok_or("Fixed")?;
    let neighbor = if id == UP {
        i.checked_sub(1)
    } else {
        Some(i + 1)
    };
    let other = neighbor
        .and_then(|n| rows.get(n))
        .filter(|r| r.group == rows[i].group)
        .ok_or("No neighbor")?;
    if !MenuOwner::component(owner, SECTIONS[other.key].0).has_component(state, app) {
        return Err("Reopen menu");
    }
    Ok(Some((rows[i].key, other.key)))
}

pub(crate) fn append(entries: &mut Vec<MenuEntry>, state: &EditorState, app: &App) {
    if matches!(
        state.context_comp,
        None | Some(CompKind::GraphicEffect(_) | CompKind::ScriptSlot(_))
    ) {
        return;
    }
    for (id, label) in [
        (UP, "Move Up in Inspector"),
        (DOWN, "Move Down in Inspector"),
        (RESET, "Reset Inspector Order"),
    ] {
        let result = target(state, app, id);
        entries.push(item_ex(
            id,
            None,
            label,
            result.err().unwrap_or("Project-wide"),
            result.is_ok(),
            false,
        ));
    }
    entries.push(MenuEntry::Separator);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) -> bool {
    if !is_command(id) {
        return false;
    }
    let target = target(state, app, id);
    state.close_menus();
    state.focus_panel = FocusPanel::Inspector;
    let next = match target {
        Ok(Some((a, b))) => {
            let mut next = state.inspector_order.priority.clone();
            let pos = |key| next.iter().position(|k| *k == key).unwrap();
            let (a, b) = (pos(a), pos(b));
            next.swap(a, b);
            next
        }
        Ok(None) => defaults(),
        Err(reason) => {
            state.status_message = reason.into();
            return true;
        }
    };
    let names: Vec<_> = next.iter().map(|&key| SECTIONS[key].1).collect();
    let result = ron::ser::to_string(&names)
        .map_err(std::io::Error::other)
        .and_then(|s| layout_file::write(&state.project_root, PATH, &s));
    match result {
        Ok(()) => {
            state.inspector_order.priority = next;
            state.inspector_order.clear_layout();
            state.inspector_pro.bump_cache();
            state.status_message =
                "Inspector display order saved for this project. Execution order unchanged.".into();
        }
        Err(error) => state.status_message = format!("Could not save Inspector order. {error}"),
    }
    true
}

/// Reset the project-wide Inspector display order directly from the panel menu,
/// bypassing the component context-menu ownership gate.
pub(crate) fn reset_project_order(state: &mut EditorState) {
    let next = defaults();
    let names: Vec<_> = next.iter().map(|&key| SECTIONS[key].1).collect();
    #[cfg(test)]
    let skip_disk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .ok()
        .is_some_and(|repo| state.project_root.canonicalize().ok().as_ref() == Some(&repo));
    #[cfg(not(test))]
    let skip_disk = false;
    let result = if skip_disk {
        Ok(())
    } else {
        ron::ser::to_string(&names)
            .map_err(std::io::Error::other)
            .and_then(|s| layout_file::write(&state.project_root, PATH, &s))
    };
    match result {
        Ok(()) => {
            state.inspector_order.priority = next;
            state.inspector_order.clear_layout();
            state.inspector_pro.bump_cache();
            state.status_message =
                "Inspector display order reset to default for this project.".into();
        }
        Err(error) => state.status_message = format!("Could not reset Inspector order. {error}"),
    }
}

#[cfg(test)]
mod tests;
