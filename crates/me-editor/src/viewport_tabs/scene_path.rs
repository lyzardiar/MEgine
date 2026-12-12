//! Scene breadcrumbs only navigate Project. Never route a file hit through
//! the double-click/open command, including for a modified scene.
use crate::{kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Component, PathBuf},
};

const PREFIX: &str = "ScenePath_";
const BETWEEN: f32 = 26.0; // 16px chevron and two 5px row gaps.

/// Bind the hit tree to a mounted path, not just the number of components.
/// Don't query disk during layout. The Project handler validates on click/resume.
fn path(state: &EditorState) -> Option<(PathBuf, u64)> {
    let scene = state.absolute_scene_path(state.active_scene_path.as_deref()?);
    let relative = scene.strip_prefix(&state.assets_root).ok()?;
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let mut hash = DefaultHasher::new();
    (&state.project_root, &state.assets_root, &scene).hash(&mut hash);
    Some((scene, hash.finish()))
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(hit) = name.strip_prefix(PREFIX) else {
        return false;
    };
    if !crate::modal_windows::blocks_workspace(state)
        && let Some((scene, hash)) = path(state)
        && let Some((token, up)) = hit.split_once('_')
        && token.parse::<u64>().ok() == Some(hash)
        && let Ok(up) = up.parse::<usize>()
        && let Some(target) = scene
            .ancestors()
            .nth(up)
            .filter(|p| p.starts_with(&state.assets_root))
    {
        crate::project_panel::hit::locate_scene(state, app, scene.clone(), target);
    }
    true
}

// Keep the dirty marker outside the truncated name, including on narrow panels.
fn fit(name: &str, dirty: bool, width: f32) -> String {
    let suffix = if dirty { "*" } else { "" };
    let fits = |s: &str| kit::measure(s, 12.0, FontKind::Sans) <= width;
    let full = format!("{name}{suffix}");
    if fits(&full) {
        return full;
    }
    let offsets = name
        .char_indices()
        .map(|(offset, _)| offset)
        .collect::<Vec<_>>();
    let end = offsets.partition_point(|&offset| fits(&format!("{}…{suffix}", &name[..offset])));
    if end == 0 {
        return suffix.to_owned();
    }
    format!("{}…{suffix}", &name[..offsets[end - 1]])
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32) {
    let Some((scene, token)) = path(state).filter(|_| width >= 36.0) else {
        // Preserve the location of external files when the full passive label fits.
        let label = state
            .active_scene_path
            .as_deref()
            .map(|p| {
                let full = state.rel_path(p);
                if kit::measure(&full, 12.0, FontKind::Sans) + 10.0 <= width {
                    full
                } else {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(full)
                }
            })
            .unwrap_or_else(|| state.active_scene_name.clone());
        let text = fit(
            label.trim_end_matches(".ron"),
            state.scene_dirty,
            width - 2.0,
        );
        if !text.is_empty() && width >= 10.0 {
            let node = kit::text(
                tree,
                "SceneBreadcrumb::file",
                &text,
                12.0,
                pk::TEXT,
                FontKind::Sans,
                Some(width),
            );
            tree.add_child(parent, node);
        }
        return;
    };

    let mut visible = Vec::new();
    let mut remaining = width;
    for (up, part) in scene
        .ancestors()
        .take_while(|p| p.starts_with(&state.assets_root))
        .enumerate()
    {
        let Some(name) = part.file_name() else { break };
        let name = name.to_string_lossy();
        let file = up == 0;
        let lead = (file && remaining >= 82.0).then_some(ic::FLAME);
        let label = fit(
            if file {
                name.trim_end_matches(".ron")
            } else {
                &name
            },
            file && state.scene_dirty,
            remaining - kit::text_btn_width("", lead.is_some(), false),
        );
        if label.is_empty() {
            break;
        }
        let used = kit::text_btn_width(&label, lead.is_some(), false);
        if used > remaining {
            break;
        }
        visible.push((up, lead, label));
        remaining -= used + BETWEEN;
        if remaining < 52.0 {
            break;
        }
    }
    for (index, (up, lead, label)) in visible.into_iter().rev().enumerate() {
        if index > 0 {
            let sep = kit::icon(
                tree,
                format!("SceneBreadcrumb::sep{index}"),
                ic::CHEVRON_RIGHT,
                12.0,
                pk::MUTED,
            );
            tree.add_child(parent, sep);
        }
        let button = kit::text_btn(
            tree,
            state,
            &format!("{PREFIX}{token}_{up}"),
            lead,
            &label,
            false,
            22.0,
            false,
            false,
            pk::TEXT,
        );
        if lead.is_some() {
            let icon = tree.get(button).unwrap().children[0];
            tree.set_style(
                icon,
                me_ui::UiStyle {
                    text_color: pk::PINK,
                    ..tree.get(icon).unwrap().style
                },
            );
        }
        tree.add_child(parent, button);
    }
}
