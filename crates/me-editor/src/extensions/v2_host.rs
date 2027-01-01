//! Editor Extension API v2 host: custom dock panels, custom inspector drawers,
//! panel action dispatch, and asset import post-process hooks.

#[path = "v2_host_io.rs"]
mod io;
pub(crate) use io::{ExtUiWidget, ScopedProjectHost, parse_widgets};
use io::{clamp_text, render_widgets};

use super::package::{ExtensionPermission, Package};
use super::single_line;
use crate::insp_widgets::{component_header, section_body};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_script::editor_extension::{V2_RESULT_LIMIT, call_entry_with_host};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const MAX_IMPORTED_PATHS: usize = 64;

#[derive(Default)]
pub(crate) struct V2Cache {
    panels: HashMap<(String, String), (u64, u64, Result<Vec<ExtUiWidget>, String>)>,
    inspectors: HashMap<(String, String), (u64, u64, u64, Result<Vec<ExtUiWidget>, String>)>,
    pub(crate) folded_inspectors: HashSet<String>,
    pub(crate) failed: HashMap<String, String>,
    pub(crate) action_revision: u64,
}

impl V2Cache {
    pub(crate) fn is_failed(&self, ext_id: &str) -> bool {
        self.failed.contains_key(ext_id)
    }

    pub(crate) fn record_failure(&mut self, ext_id: &str, err: String) {
        self.failed.insert(ext_id.to_owned(), err);
        self.action_revision = self.action_revision.wrapping_add(1);
    }

    pub(crate) fn clear_extension(&mut self, ext_id: &str) {
        self.panels.retain(|(id, _), _| id != ext_id);
        self.inspectors.retain(|(id, _), _| id != ext_id);
        self.failed.remove(ext_id);
        self.action_revision = self.action_revision.wrapping_add(1);
    }
}

pub(crate) fn panel_key(ext_id: &str, panel_id: &str) -> String {
    format!("ext:{ext_id}:{panel_id}")
}

pub(crate) fn parse_panel_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("ext:")?;
    let (ext_id, panel_id) = rest.split_once(':')?;
    if ext_id.is_empty() || panel_id.is_empty() || panel_id.contains(':') {
        return None;
    }
    Some((ext_id, panel_id))
}

fn selection_fingerprint(state: &EditorState) -> u64 {
    let mut hash: u64 = 1469598103934665603;
    for entity in state.selected_entities() {
        hash ^= entity.to_bits();
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

fn entity_inspector_fingerprint(app: &App, entity: Entity) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entity.to_bits().hash(&mut hasher);
    if let Some(name) = app.world.get::<me_scene::SceneName>(entity) {
        name.0.hash(&mut hasher);
    }
    if let Some(t) = app.world.get::<me_ecs::LocalTransform>(entity) {
        for v in t.translation { v.to_bits().hash(&mut hasher); }
        for v in t.rotation { v.to_bits().hash(&mut hasher); }
        for v in t.scale { v.to_bits().hash(&mut hasher); }
    }
    hasher.finish()
}

pub(super) fn v2_context(state: &EditorState, app: &App, pkg: &Package, extra: Value) -> String {
    let mut map = serde_json::Map::new();
    map.insert("api".into(), json!(2));
    if let Value::Object(extra_map) = extra {
        for (k, v) in extra_map {
            map.insert(k, v);
        }
    }
    if pkg.manifest.allows(ExtensionPermission::SelectionRead) {
        let selected = state.selected_entities();
        let objects: Vec<_> = selected.iter().take(32).filter_map(|&entity| {
            let name = app.world.get::<me_scene::SceneName>(entity)?;
            let transform = app.world.get::<me_ecs::LocalTransform>(entity).map(|t| json!({
                "position": t.translation, "rotation": t.rotation, "scale": t.scale
            }));
            Some(json!({ "name": name.0.chars().take(128).collect::<String>(), "local": transform }))
        }).collect();
        map.insert("selectionCount".into(), json!(selected.len()));
        map.insert("selection".into(), json!(objects));
    }
    Value::Object(map).to_string()
}

pub(super) fn host_for(state: &EditorState, pkg: &Package) -> ScopedProjectHost {
    ScopedProjectHost::new(
        state.project_root.clone(),
        pkg.manifest.allows(ExtensionPermission::ProjectRead),
        pkg.manifest.allows(ExtensionPermission::ProjectWrite),
    )
}

fn entity_matches_component(app: &App, entity: Entity, target: &str) -> bool {
    match target {
        "Transform" => app.world.get::<me_ecs::LocalTransform>(entity).is_some(),
        "MeshRenderer" => app.world.get::<me_render::MeshRenderer>(entity).is_some(),
        "Camera3D" => app.world.get::<me_render::Camera3D>(entity).is_some(),
        "DirectionalLight" => app.world.get::<me_render::DirectionalLight>(entity).is_some(),
        "PointLight" => app.world.get::<me_render::PointLight>(entity).is_some(),
        "SpotLight" => app.world.get::<me_render::SpotLight>(entity).is_some(),
        "RigidBody3D" => app.world.get::<me_physics::RigidBody3D>(entity).is_some(),
        "Collider3D" => app.world.get::<me_physics::Collider3D>(entity).is_some(),
        "NetworkObject3D" => app.world.get::<me_scene::NetworkObject3D>(entity).is_some(),
        "NetworkTransform3D" => app.world.get::<me_scene::NetworkTransform3D>(entity).is_some(),
        "BehaviorTreeAgent3D" => app.world.get::<me_scene::BehaviorTreeAgent3D>(entity).is_some(),
        "Vehicle3D" => app.world.get::<me_physics::Vehicle3D>(entity).is_some(),
        "Cloth3D" => app.world.get::<me_physics::Cloth3D>(entity).is_some(),
        "SoftBody3D" => app.world.get::<me_physics::SoftBody3D>(entity).is_some(),
        "AudioSource" => app.world.get::<me_audio::AudioSource>(entity).is_some(),
        _ => false,
    }
}

pub(crate) fn build_extension_panel(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    key: &str,
    w: f32,
    h: f32,
) -> UiNodeId {
    let root = tree.spawn(
        format!("ExtPanel_{key}"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            pad: Some([10.0, 10.0, 10.0, 10.0]),
            gap: 6.0,
            fill_color: pk::EDITOR,
            corner_radius: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let Some((ext_id, panel_id)) = parse_panel_key(key) else {
        let msg = kit::text(tree, "ExtPanelInvalid", "Invalid extension panel ID.", 12.0, pk::ERR, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    };
    let Some(manager) = state.tools.extensions.as_deref() else {
        let msg = kit::text(tree, "ExtPanelNone", "Extension manager not loaded.", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    };
    if manager.project != state.project_root || !manager.ready() {
        let msg = kit::text(tree, "ExtPanelUnavail", "Extension storage unavailable.", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    }
    let Some(pkg) = manager.package_by_id(ext_id) else {
        let msg = kit::text(tree, "ExtPanelMissing", &format!("Extension '{ext_id}' is not installed."), 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    };
    if let Some(err) = manager.v2_cache.borrow().failed.get(ext_id).cloned() {
        let msg = kit::text(tree, format!("ExtPanelErr_{ext_id}"), &single_line(&format!("Disabled after error: {err}")), 11.5, pk::ERR, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    }
    if !manager.is_granted(ext_id) || !pkg.manifest.allows(ExtensionPermission::PanelRender) {
        let msg = kit::text(tree, "ExtPanelDisabled", &format!("Enable '{ext_id}' with panel.render permission to view this panel."), 12.0, pk::WARN, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    }
    let Some(decl) = pkg.manifest.panels.iter().find(|p| p.id == panel_id) else {
        let msg = kit::text(tree, "ExtPanelNoDecl", "Declared panel not found.", 12.0, pk::ERR, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    };
    let title = kit::text(tree, format!("ExtPanelTitle_{ext_id}_{panel_id}"), &decl.title, 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(root, title);
    let sep = kit::hline(tree, format!("ExtPanelSep_{ext_id}_{panel_id}"));
    tree.add_child(root, sep);

    let sel_fp = selection_fingerprint(state);
    let rev = manager.v2_revision();
    let cache_key = (ext_id.to_owned(), panel_id.to_owned());
    let rendered = {
        let mut cache = manager.v2_cache.borrow_mut();
        if let Some(err) = cache.failed.get(ext_id).cloned() {
            Err(format!("Disabled after error: {err}"))
        } else if let Some((c_rev, c_sel, res)) = cache.panels.get(&cache_key)
            && *c_rev == rev && *c_sel == sel_fp
        {
            res.clone()
        } else {
            let ctx = v2_context(state, app, pkg, json!({ "panelId": panel_id }));
            let mut host = host_for(state, pkg);
            let res = call_entry_with_host(&pkg.source, "renderPanel", &ctx, V2_RESULT_LIMIT, &mut host)
                .and_then(|json_str| parse_widgets(&json_str));
            if let Err(ref err) = res { cache.record_failure(ext_id, err.clone()); }
            cache.panels.insert(cache_key, (rev, sel_fp, res.clone()));
            res
        }
    };
    match rendered {
        Ok(widgets) => {
            let btn_prefix = format!("ExtV2Btn::{ext_id}::{panel_id}");
            render_widgets(tree, state, root, &format!("ExtP_{ext_id}_{panel_id}"), Some(&btn_prefix), &widgets);
        }
        Err(err) => {
            let msg = kit::text(tree, format!("ExtPanelErr_{ext_id}"), &single_line(&err), 11.5, pk::ERR, FontKind::Sans, None);
            tree.add_child(root, msg);
        }
    }
    root
}

pub(crate) fn build_extension_inspectors(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    content: UiNodeId,
    entity: Entity,
) {
    let Some(manager) = state.tools.extensions.as_deref() else { return; };
    if manager.project != state.project_root || !manager.ready() { return; }
    let rev = manager.v2_revision();
    let ent_bits = entity.to_bits();
    let ent_fp = entity_inspector_fingerprint(app, entity);
    for pkg in manager.granted_packages() {
        let ext_id = &pkg.manifest.id;
        if pkg.manifest.api < 2 || !pkg.manifest.allows(ExtensionPermission::InspectorDraw) || pkg.manifest.inspectors.is_empty() {
            continue;
        }
        for insp in &pkg.manifest.inspectors {
            if let Some(target) = &insp.target_component
                && !entity_matches_component(app, entity, target)
            {
                continue;
            }
            let fold_id = format!("Fold_ExtInsp_{ext_id}_{}", insp.id);
            let open = !manager.v2_cache.borrow().folded_inspectors.contains(&fold_id);
            component_header(tree, state, content, &fold_id, Some((ic::PACKAGE, pk::ACCENT)), &insp.title, open, None);
            if !open { continue; }
            let sec_id = format!("ExtInspBody_{ext_id}_{}", insp.id);
            let sec = section_body(tree, &sec_id);
            tree.add_child(content, sec);

            let cache_key = (ext_id.clone(), insp.id.clone());
            let rendered = {
                let mut cache = manager.v2_cache.borrow_mut();
                if let Some(err) = cache.failed.get(ext_id).cloned() {
                    Err(format!("Disabled after error: {err}"))
                } else if let Some((c_rev, c_ent, c_fp, res)) = cache.inspectors.get(&cache_key)
                    && *c_rev == rev && *c_ent == ent_bits && *c_fp == ent_fp
                {
                    res.clone()
                } else {
                    let comp_name = insp.target_component.as_deref().unwrap_or("");
                    let ctx = v2_context(state, app, pkg, json!({
                        "inspectorId": insp.id,
                        "entityBits": ent_bits.to_string(),
                        "targetComponent": comp_name,
                    }));
                    let mut host = host_for(state, pkg);
                    let res = call_entry_with_host(&pkg.source, "renderInspector", &ctx, V2_RESULT_LIMIT, &mut host)
                        .and_then(|json_str| parse_widgets(&json_str));
                    if let Err(ref err) = res { cache.record_failure(ext_id, err.clone()); }
                    cache.inspectors.insert(cache_key, (rev, ent_bits, ent_fp, res.clone()));
                    res
                }
            };
            match rendered {
                Ok(widgets) => {
                    let btn_prefix = format!("ExtV2InspBtn::{ext_id}::{}", insp.id);
                    render_widgets(tree, state, sec, &format!("ExtI_{ext_id}_{}", insp.id), Some(&btn_prefix), &widgets);
                }
                Err(err) => {
                    let msg = kit::text(tree, format!("ExtInspErr_{ext_id}"), &single_line(&err), 11.0, pk::ERR, FontKind::Sans, None);
                    tree.add_child(sec, msg);
                }
            }
        }
    }
}

pub(crate) fn notify_asset_postprocess(state: &mut EditorState, imported_paths: &[String]) {
    if imported_paths.is_empty() { return; }
    let Some(mut manager) = state.tools.extensions.take() else { return; };
    if manager.project == state.project_root && manager.ready() {
        let capped: Vec<String> = imported_paths.iter().take(MAX_IMPORTED_PATHS).map(|p| clamp_text(p, 240)).collect();
        let jobs: Vec<(String, String, bool, bool, bool)> = manager
            .granted_packages()
            .filter(|p| {
                p.manifest.api >= 2
                    && p.manifest.allows(ExtensionPermission::AssetPostprocess)
                    && p.manifest.hooks.iter().any(|h| h == "asset.postprocess")
            })
            .map(|p| (
                p.manifest.id.clone(),
                p.source.clone(),
                p.manifest.allows(ExtensionPermission::ConsoleWrite),
                p.manifest.allows(ExtensionPermission::ProjectRead),
                p.manifest.allows(ExtensionPermission::ProjectWrite),
            ))
            .collect();
        let ctx = json!({ "api": 2, "importedPaths": capped }).to_string();
        for (ext_id, source, can_log, allow_read, allow_write) in jobs {
            let mut host = ScopedProjectHost::new(state.project_root.clone(), allow_read, allow_write);
            match call_entry_with_host(&source, "onAssetImported", &ctx, V2_RESULT_LIMIT, &mut host) {
                Ok(out) => {
                    let text = single_line(&out);
                    if can_log && !text.trim().is_empty() {
                        state.log("INFO", format!("[{ext_id}] {text}"));
                    }
                }
                Err(err) => {
                    let msg = single_line(&err);
                    manager.revoke_grant(&ext_id, msg.clone());
                    state.log("WARN", format!("[{ext_id}] Disabled after post-process error: {msg}"));
                }
            }
        }
    }
    state.tools.extensions = Some(manager);
}

pub(crate) fn handle_v2_command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if name.starts_with("Fold_ExtInsp_") {
        if let Some(manager) = state.tools.extensions.as_deref() {
            let mut cache = manager.v2_cache.borrow_mut();
            if !cache.folded_inspectors.remove(name) {
                cache.folded_inspectors.insert(name.to_owned());
            }
        }
        return true;
    }
    if let Some(rest) = name.strip_prefix("ExtOpenPanel::") {
        let Some((ext_id, panel_id)) = rest.split_once("::") else { return false; };
        let title = state.tools.extensions.as_deref()
            .and_then(|m| m.package_by_id(ext_id))
            .and_then(|p| p.manifest.panels.iter().find(|d| d.id == panel_id))
            .map(|d| d.title.clone());
        if let Some(title) = title {
            let key = panel_key(ext_id, panel_id);
            state.open_dock_panel(&key, &title, &["inspector", "console", "project"]);
        }
        return true;
    }
    let (entry, rest, extra_fn): (&str, &str, fn(&str, &str) -> Value) =
        if let Some(r) = name.strip_prefix("ExtV2Btn::") {
            ("onPanelAction", r, |panel_id, action_id| json!({ "panelId": panel_id, "actionId": action_id }))
        } else if let Some(r) = name.strip_prefix("ExtV2InspBtn::") {
            ("onInspectorAction", r, |insp_id, action_id| json!({ "inspectorId": insp_id, "actionId": action_id }))
        } else {
            return false;
        };
    let mut parts = rest.splitn(3, "::");
    let (Some(ext_id), Some(owner_id), Some(action_id)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let Some(mut manager) = state.tools.extensions.take() else { return true; };
    let result = if manager.project == state.project_root && manager.ready() && manager.is_granted(ext_id) {
        manager.package_by_id(ext_id).map(|pkg| {
            let ctx = v2_context(state, app, pkg, extra_fn(owner_id, action_id));
            let mut host = host_for(state, pkg);
            let can_log = pkg.manifest.allows(ExtensionPermission::ConsoleWrite);
            let res = call_entry_with_host(&pkg.source, entry, &ctx, V2_RESULT_LIMIT, &mut host);
            (res, can_log)
        })
    } else {
        None
    };
    if let Some((res, can_log)) = result {
        match res {
            Ok(output) => {
                let text = single_line(&output);
                if can_log && !text.trim().is_empty() {
                    state.log("INFO", format!("[{ext_id}] {text}"));
                }
                manager.v2_cache.borrow_mut().clear_extension(ext_id);
            }
            Err(err) => {
                let msg = single_line(&err);
                manager.revoke_grant(ext_id, msg.clone());
                state.log("WARN", format!("[{ext_id}] Disabled after action error: {msg}"));
            }
        }
    }
    state.tools.extensions = Some(manager);
    true
}
