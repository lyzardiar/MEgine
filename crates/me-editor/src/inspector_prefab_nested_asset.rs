use super::{prefab::{self, prefab_ops}, script};
use crate::{keyboard::EditorKeyInput, kit, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_scene::{EntityRecord, PrefabAsset, PrefabSourceRef, prefab_diff::{PrefabFieldId, PrefabFieldValue}, prefab_instance::nested::{NestedPositionImpact, NestedPrefabWorkspace, NestedRevertScope, RegisteredNestedPrefab}};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};
use winit::keyboard::KeyCode;

pub(crate) const ANCHOR: &str = "InspPrefabNestedAsset";
const PREFIX: &str = "PrefabNestedAsset";
const OPEN: &str = "PrefabNestedAssetOpen";
const RETURN: &str = "PrefabNestedAssetReturn";
const SAVE: &str = "PrefabNestedAssetSave";
const RESCAN: &str = "PrefabNestedAssetRescan";
const CANCEL: &str = "PrefabNestedAssetCancel";
const UNDO: &str = "PrefabNestedAssetUndo";
const REDO: &str = "PrefabNestedAssetRedo";
const INSERT: &str = "PrefabNestedAssetInsert";
const MOVE: &str = "PrefabNestedAssetMove_";
const REMOVE: &str = "PrefabNestedAssetRemove_";
const LOCATE: &str = "PrefabNestedAssetLocateChild_";
const POSITION: &str = "PrefabNestedAssetRevertPosition_";
const COMPONENT: &str = "PrefabNestedAssetRevertComponent_";
const FIELD: &str = "PrefabNestedAssetRevertField_";
const EDIT: &str = "PrefabNestedAssetEditMember_";
const INPUT: &str = "PrefabNestedAssetInput_";
const ACCEPT: &str = "PrefabNestedAssetAcceptEdit";
const DISMISS: &str = "PrefabNestedAssetDismissEdit";
const CONFIRM: &str = "PrefabNestedAssetConfirmRemove";
const REPAIR: &str = "PrefabNestedAssetRepairReference_";

#[derive(Default)]
pub(crate) struct AssetWorkspace {
    session: Option<Session>,
}

struct Session {
    project: PathBuf,
    path: PathBuf,
    source: PrefabSourceRef,
    workspace: NestedPrefabWorkspace,
    effective: Result<(RegisteredNestedPrefab, PrefabAsset), String>,
    removal: Option<(u64, NestedPositionImpact)>,
    form: Option<Form>,
    message: Option<(String, bool)>,
}

impl Session {
    fn resolve(&mut self) { self.effective = self.workspace.resolve(); }

    fn records(&self) -> &[EntityRecord] {
        &self.effective.as_ref().map_or_else(|_| self.workspace.authored(), |(_, asset)| asset).entities
    }
}

#[derive(Clone, Copy)]
enum Edit { Insert, Move(u64), Field(u64), Reference(u64) }

struct Form {
    edit: Edit,
    inputs: Vec<(&'static str, String)>,
    return_focus: String,
    replace: bool,
}

impl Form {
    fn apply(&self, workspace: &mut NestedPrefabWorkspace) -> Result<(), String> {
        let value = |index: usize| self.inputs[index].1.trim();
        let host = |index| value(index).parse::<u64>().map_err(|_| "Enter a parent member ID".to_owned());
        let order = |index| value(index).parse::<u32>().map_err(|_| "Enter a zero-based sibling index".to_owned());
        let translation = |index| ron::from_str::<[f32; 3]>(value(index)).map_err(|error| format!("Translation: {error}"));
        match self.edit {
            Edit::Insert => workspace.insert_position(&PrefabSourceRef { guid: None, path: value(0).replace('\\', "/") }, host(1)?, order(2)?, translation(3)?).map(|_| ()),
            Edit::Move(root) => {
                let anchored = ron::from_str::<[f32; 2]>(value(3)).map_err(|error| format!("Anchored position: {error}"))?;
                workspace.move_position(root, host(0)?, order(1)?, translation(2)?, anchored)
            }
            Edit::Field(member) | Edit::Reference(member) => {
                let field = parse_field(value(0))?;
                let payload = if value(1).is_empty() { None } else {
                    let raw = ron::value::RawValue::from_ron(value(1)).map_err(|error| error.to_string())?;
                    Some(PrefabFieldValue::new(raw).map_err(|error| error.to_string())?)
                };
                if matches!(self.edit, Edit::Reference(_)) { workspace.repair_reference(member, &field, payload.as_ref()) }
                else { workspace.set_field(member, &field, payload.as_ref()) }
            }
        }
    }
}

fn parse_field(value: &str) -> Result<PrefabFieldId, String> {
    value.parse::<PrefabFieldId>().map_err(|error| error.to_string())
}

fn selected(state: &EditorState) -> Option<&Path> { prefab::variant_asset::selected(state) }

fn session(state: &EditorState) -> Option<&Session> {
    let path = selected(state)?;
    state.nested_prefab_asset.session.as_ref().filter(|session| session.path == path && session.project == state.project_root)
}

fn editable(state: &EditorState) -> bool { !state.is_playing && !prefab::apply::writing(state) }

pub(super) fn build(tree: &mut UiTree, state: &EditorState, width: f32, height: f32) -> Option<UiNodeId> {
    let path = selected(state)?;
    let active = session(state);
    let inspection = active.is_none().then(|| state.inspect_prefab_asset(path));
    let entry = inspection.as_ref().and_then(|inspection| inspection.entry.as_ref());
    if active.is_none() && !entry.is_some_and(|entry| entry.variant.is_none() && entry.variant_issue.is_none() && (entry.nested_issue.is_some() || entry.template.is_some())) { return None; }
    state.prefab_ui.tab_order.borrow_mut().clear();
    let outer = tree.spawn("InspectorOuter", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), fill_color: pk::SIDE, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
    });
    let header = tree.spawn(ANCHOR, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(28.0), fill_color: pk::TITLE_BOX, pad: Some([5.0, 4.0, 5.0, 4.0]), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
    });
    script::wrapped(tree, header, "InspPrefabNestedAsset::title", "Prefab Asset", pk::HI, (width - 10.0).max(1.0));
    tree.add_child(outer, header);
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some((height - 28.0).max(1.0)), clip_children: true, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(outer, body);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, absolute_pos: Some([0.0, -state.prefab_ui.reveal_scroll.get().unwrap_or(state.insp_scroll).max(0.0)]),
        width: Some(width), gap: 3.0, pad: Some([10.0, 6.0, 10.0, 6.0]), corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(body, content);
    let mut panel = Panel { tree, state, content, width: (width - 20.0).max(1.0) };
    panel.lines("ParentPath", &state.rel_path(path), pk::HI);
    if !editable(state) { panel.lines("ReadOnly", "Prefab editing is unavailable during Play or a source write.", pk::WARN); }
    if let Some(active) = active {
        panel.workspace(active);
    } else {
        if let Some(parent) = state.nested_prefab_asset.session.as_ref().filter(|session| session.project == state.project_root) {
            panel.lines("OpenWorkspace", &format!("Open workspace · {}", parent.source.path), pk::PREFAB_BLUE);
            panel.action(RETURN, "Return to Parent Workspace", true);
        } else { panel.action(OPEN, "Open Parent Workspace", editable(state)); }
        if let Some(issue) = entry.and_then(|entry| entry.nested_issue.as_ref()) {
            panel.lines("Issue", &issue.to_string(), pk::WARN);
        } else {
            // The passive asset view takes precedence over the generic Inspector.
            // The open workspace below edits a draft and must never show stale disk pixels.
            crate::inspector_components::static_preview::attach(
                panel.tree, panel.content, state, path, panel.width, height - 104.0,
            );
        }
    }
    Some(outer)
}

struct Panel<'a> { tree: &'a mut UiTree, state: &'a EditorState, content: UiNodeId, width: f32 }

impl Panel<'_> {
    fn lines(&mut self, id: &str, value: &str, color: [f32; 4]) {
        script::wrapped(self.tree, self.content, &format!("{PREFIX}::{id}"), value, color, self.width);
    }

    fn action(&mut self, id: &str, label: &str, enabled: bool) {
        script::button(self.tree, self.state, self.content, id, label, None, Some(self.width), enabled);
        if enabled { self.state.prefab_ui.tab_order.borrow_mut().push(id.into()); }
    }

    fn workspace(&mut self, session: &Session) {
        let editable = editable(self.state);
        let can_edit = editable && session.effective.is_ok();
        let idle = session.form.is_none() && session.removal.is_none();
        self.action(SAVE, "Save Parent Prefab", can_edit && idle);
        self.action(RESCAN, "Re-scan Sources", editable);
        self.action(CANCEL, "Cancel Workspace", true);
        self.action(UNDO, "Undo Workspace Edit", editable && idle);
        self.action(REDO, "Redo Workspace Edit", editable && idle);
        if idle && let Some((message, failed)) = &session.message { self.lines("Status", message, if *failed { pk::WARN } else { pk::HI }); }
        if let Err(issue) = &session.effective {
            let count = session.records().iter().filter_map(|record| record.prefab_link.as_ref()).flat_map(|link| &link.overridden_fields)
                .filter(|key| !me_scene::prefab_diff::is_override_metadata(key)).count();
            self.lines("Stored", &format!("Stored ({count})"), pk::WARN);
            self.lines("Issue", issue, pk::WARN);
            self.lines("Blocked", "Save and Revert require healthy sources. Re-scan repaired links. If a source changed, cancel and reopen the workspace.", pk::WARN);
        }
        if let Some(form) = &session.form {
            self.form(form, session.message.as_ref());
            return;
        }
        if let Some((root, impact)) = &session.removal {
            self.removal(*root, impact);
            return;
        }
        self.action(INSERT, "Embed Prefab…", can_edit);
        let mut positions: BTreeMap<u64, Vec<&EntityRecord>> = BTreeMap::new();
        let mut hosts = Vec::new();
        for record in session.records() {
            if let Some(link) = &record.prefab_link { positions.entry(link.instance_root_id).or_default().push(record); }
            else { hosts.push(format!("{} ({})", record.name, record.stable_id)); }
        }
        if !hosts.is_empty() {
            self.lines("Hosts", &format!("Parent hosts · {}", hosts.join(", ")), pk::MUTED);
        }
        for (root, members) in positions {
            let nested = session.effective.as_ref().ok().map(|(info, _)| info);
            self.position(root, &members, nested, can_edit, editable);
        }
    }

    fn position(&mut self, root: u64, members: &[&EntityRecord], nested: Option<&RegisteredNestedPrefab>, can_edit: bool, can_repair: bool) {
        let source = nested.and_then(|info| info.positions.get(&root)).map(|position| position.child.path.as_str());
        let record = members.iter().find(|record| record.stable_id == root);
        let link = record.unwrap_or(&members[0]).prefab_link.as_ref().unwrap();
        let name = record.map_or("Missing root", |record| record.name.as_str());
        self.lines(&format!("Position{root}"), &format!("{name} · Position {root}"), pk::PREFAB_BLUE);
        self.lines(&format!("Source{root}"), &format!("Child source · {}", source.unwrap_or(&link.source.path)), pk::HI);
        self.action(&format!("{LOCATE}{root}"), "Inspect Child Source", source.is_some());
        if let Some(record) = record {
            self.lines(&format!("Placement{root}"), &format!("Host {} · Order {}", record.parent_id.unwrap_or_default(), record.sibling_index), pk::MUTED);
        }
        self.action(&format!("{POSITION}{root}"), "Revert Position to Child", can_edit);
        self.action(&format!("{MOVE}{root}"), "Move / Reorder Position…", can_edit);
        self.action(&format!("{REMOVE}{root}"), "Remove Position…", can_repair);
        for member in members {
            let id = member.stable_id;
            self.lines(&format!("Member{id}"), &format!("{} · Member {id}", member.name), pk::HI);
            self.action(&format!("{EDIT}{id}"), "Edit Member Field…", can_edit);
            let ancestry = nested.map(|info| info.ancestry(id)).unwrap_or_default();
            let deep = ancestry.len() > 1;
            if deep {
                self.lines(&format!("Origin{id}"), &prefab::nested_origin(ancestry.len(), "P"), pk::PREFAB_BLUE);
                for (index, hop) in ancestry.iter().enumerate() {
                    self.lines(&format!("Hop{id}/{index}"), &prefab::nested_hop(index, hop), pk::MUTED);
                }
            }
            let mut components = BTreeSet::new();
            for key in &member.prefab_link.as_ref().unwrap().overridden_fields {
                if me_scene::prefab_diff::is_override_metadata(key) { continue; }
                let Ok(field) = parse_field(key) else { continue };
                if let Some(component) = field.inspector_component() { components.insert(component.to_owned()); }
                if field.is_root_placement(id == root) { continue; }
                let label = if deep { format!("P override · {key}") } else { key.clone() };
                self.lines(&format!("Field{id}/{key}"), &label, pk::MUTED);
                self.action(&format!("{FIELD}{id}/{key}"), "Revert Field to Child", can_edit);
            }
            for key in components {
                self.lines(&format!("Component{id}/{key}"), &key, pk::MUTED);
                self.action(&format!("{COMPONENT}{id}/{key}"), "Revert Component to Child", can_edit);
            }
        }
    }

    fn form(&mut self, form: &Form, message: Option<&(String, bool)>) {
        let title = match form.edit {
            Edit::Insert => "Embed Child Prefab".into(), Edit::Move(root) => format!("Move Position {root}"),
            Edit::Field(member) => format!("Edit Member {member}"), Edit::Reference(member) => format!("Repair Reference on {member}"),
        };
        self.lines("Edit", &title, pk::PREFAB_BLUE);
        for (i, (label, value)) in form.inputs.iter().enumerate() {
            self.lines(&format!("Label{i}"), label, pk::MUTED);
            let id = format!("{INPUT}{i}");
            let focused = input_index(self.state) == Some(i);
            let node = kit::search_box(self.tree, &id, value, "", focused, &self.state.ime_preedit);
            let style = self.tree.get(node).unwrap().style;
            self.tree.set_style(node, UiStyle { width: Some(self.width), flex_grow: 0.0, flex_shrink: 0.0, ..style });
            self.tree.add_child(self.content, node);
            if editable(self.state) { self.state.prefab_ui.tab_order.borrow_mut().push(id); }
            if matches!(form.edit, Edit::Insert) && i == 0 { self.lines("ChildInputPath", value, pk::HI); }
        }
        if let Some((message, failed)) = message { self.lines("EditStatus", message, if *failed { pk::WARN } else { pk::HI }); }
        self.action(ACCEPT, "Apply to Workspace", editable(self.state));
        self.action(DISMISS, "Back", true);
    }

    fn removal(&mut self, root: u64, impact: &NestedPositionImpact) {
        self.lines("Removal", &format!("Remove Position {root} from Parent Prefab?"), pk::WARN);
        for (member, key) in &impact.overrides {
            self.lines(&format!("Removed{member}/{key}"), &format!("Discard {member}/{key}"), pk::HI);
        }
        if !impact.inbound_references.is_empty() { self.lines("References", "Repair inbound references before removing this position.", pk::WARN); }
        for (index, (member, key, target)) in impact.inbound_references.iter().enumerate() {
            self.lines(&format!("Reference{index}"), &format!("{member}/{key} → {target}"), pk::HI);
            self.action(&format!("{REPAIR}{index}"), "Repair Reference…", editable(self.state));
        }
        self.action(CONFIRM, "Confirm Position Removal", editable(self.state) && impact.inbound_references.is_empty());
        self.action(DISMISS, "Back", true);
    }
}

pub(crate) fn place_focus(tree: &mut UiTree, state: &EditorState) -> bool {
    use crate::workspace::find_rect;
    if state.focus_panel != FocusPanel::Inspector || state.open_menu != OpenMenu::None || find_rect(tree, ANCHOR).is_none() { return false; }
    let Some(target) = prefab_ops::keyboard_target(state) else { return false; };
    let Some((button, rect, style)) = tree.iter().find(|(_, node)| node.name == target).map(|(id, node)| (id, node.computed_rect, node.style)) else { return false; };
    tree.set_style(button, UiStyle { border_width: 1.0, border_color: pk::PINK, ..style });
    if !state.prefab_ui.reveal.replace(false) { return false; }
    let Some(body) = find_rect(tree, "InspectorBody") else { return false; };
    if rect.y >= body.y && rect.y + rect.height <= body.y + body.height { return false; }
    let Some((content, bounds, style)) = tree.iter().find(|(_, node)| node.name == "InspectorContent").map(|(id, node)| (id, node.computed_rect, node.style)) else { return false; };
    let scroll = (rect.y + rect.height * 0.5 - bounds.y - body.height * 0.5).clamp(0.0, (bounds.height - body.height).max(0.0));
    state.prefab_ui.reveal_scroll.set(Some(scroll));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    true
}

fn open(state: &mut EditorState, path: PathBuf) -> Result<(), String> {
    if state.nested_prefab_asset.session.as_ref().is_some_and(|session| session.project == state.project_root) {
        return Err("Return to the open Parent Prefab and save or cancel its workspace first".into());
    }
    let source = state.prefab_workspace_source(&path)?;
    let workspace = NestedPrefabWorkspace::open(&state.project_root, &source)?;
    let effective = workspace.resolve();
    state.nested_prefab_asset.session = Some(Session {
        project: state.project_root.clone(), path, source, workspace, effective, removal: None, form: None, message: None,
    });
    Ok(())
}

fn form(edit: Edit, inputs: Vec<(&'static str, String)>, return_focus: &str) -> Form {
    Form { edit, inputs, return_focus: return_focus.into(), replace: true }
}

fn member_field(id: &str) -> Result<(u64, PrefabFieldId), String> {
    let (member, key) = id.split_once('/').ok_or("Select a nested member and field")?;
    Ok((member.parse().map_err(|_| "Invalid nested member ID")?, parse_field(key)?))
}

fn stage_action(id: &str, session: &mut Session, focus: &mut String) -> Result<(), String> {
    if id == DISMISS {
        if let Some(form) = session.form.take() { *focus = form.return_focus; }
        else if let Some((root, _)) = session.removal.take() { *focus = format!("{REMOVE}{root}"); }
        return Ok(());
    }
    if id == ACCEPT {
        let form = session.form.as_ref().ok_or("No edit is open")?;
        form.apply(&mut session.workspace)?;
        *focus = form.return_focus.clone();
        session.form = None;
        if let Some((root, impact)) = &mut session.removal { *impact = session.workspace.removal_impact(*root)?; }
        return Ok(());
    }
    if let Some(index) = id.strip_prefix(INPUT).and_then(|index| index.parse::<usize>().ok()) {
        if let Some(form) = &mut session.form { form.replace = index < form.inputs.len(); }
        return Ok(());
    }
    if id == CONFIRM {
        let (root, impact) = session.removal.as_ref().ok_or("Review the removal first")?;
        session.workspace.remove_position(*root, impact)?;
        session.removal = None;
        *focus = SAVE.into();
        return Ok(());
    }
    if let Some(index) = id.strip_prefix(REPAIR).and_then(|index| index.parse::<usize>().ok()) {
        let (member, key, _) = session.removal.as_ref().and_then(|(_, impact)| impact.inbound_references.get(index)).ok_or("Review the inbound reference first")?;
        session.form = Some(form(Edit::Reference(*member), vec![("Reference field", key.clone()), ("New value (RON, empty to clear)", String::new())], CONFIRM));
    } else if let Some(root) = id.strip_prefix(REMOVE).and_then(|root| root.parse().ok()) {
        session.removal = Some((root, session.workspace.removal_impact(root)?));
        *focus = DISMISS.into();
    } else if let Some(root) = id.strip_prefix(POSITION).and_then(|root| root.parse().ok()) {
        session.workspace.revert(NestedRevertScope::Position(root))?;
    } else if let Some(token) = id.strip_prefix(COMPONENT) {
        let (member, component) = member_field(token)?;
        session.workspace.revert(NestedRevertScope::Component { member, component })?;
        *focus = format!("{EDIT}{member}");
    } else if let Some(token) = id.strip_prefix(FIELD) {
        let (member, field) = member_field(token)?;
        session.workspace.revert(NestedRevertScope::Field { member, field })?;
        *focus = format!("{EDIT}{member}");
    } else if id == INSERT {
        let root = &session.workspace.authored().entities[0];
        let order = session.records().iter().filter(|record| record.parent_id == Some(root.stable_id)).count();
        session.form = Some(form(Edit::Insert, vec![("Child asset path", String::new()), ("Parent host ID", root.stable_id.to_string()), ("Sibling index", order.to_string()),
            ("Translation (x,y,z)", "(0.0,0.0,0.0)".into())], id));
    } else if let Some(root) = id.strip_prefix(MOVE).and_then(|root| root.parse().ok()) {
        let record = session.records().iter().find(|record| record.stable_id == root).ok_or("Position is unavailable")?;
        let translation = ron::to_string(&record.translation).map_err(|error| error.to_string())?;
        let anchored = ron::to_string(&record.rect_transform.map_or([0.0; 2], |rect| rect.anchored_position)).map_err(|error| error.to_string())?;
        session.form = Some(form(Edit::Move(root), vec![("Parent host ID", record.parent_id.unwrap_or_default().to_string()), ("Sibling index", record.sibling_index.to_string()),
            ("Translation (x,y,z)", translation), ("Anchored position (x,y)", anchored)], id));
    } else if let Some(member) = id.strip_prefix(EDIT).and_then(|member| member.parse().ok()) {
        let record = session.records().iter().find(|record| record.stable_id == member).ok_or("Member is unavailable")?;
        let field = record.prefab_link.as_ref().and_then(|link| link.overridden_fields.iter().find_map(|key| parse_field(key).ok())).unwrap_or(parse_field("name")?);
        let value = me_scene::prefab_diff::read_prefab_field(record, &field).map_err(|error| error.to_string())?;
        session.form = Some(form(Edit::Field(member), vec![("Prefab field key", field.to_string()), ("Value (RON, empty to remove)", value.map_or_else(String::new, |value| value.as_ron().to_owned()))], id));
    }
    if session.form.is_some() { *focus = format!("{INPUT}0"); }
    Ok(())
}

pub(crate) fn click(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !id.starts_with(PREFIX) { return false; }
    if !state.prefab_ui.tab_order.borrow().iter().any(|entry| entry == id) { return true; }
    run_action(id, state, app)
}

fn run_action(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(path) = selected(state).map(Path::to_owned) else { return true; };
    if matches!(id, SAVE | UNDO | REDO) && session(state).is_none_or(|s| {
        s.form.is_some() || s.removal.is_some() || id == SAVE && s.effective.is_err()
    }) { return true; }
    if id != CANCEL && id != DISMISS && id != RETURN && !id.starts_with(LOCATE) && !editable(state) { return true; }
    crate::keyboard::finish_text_focus(state, app);
    state.close_menus();
    state.focus_panel = FocusPanel::Inspector;
    state.prefab_asset_focus = true;
    let mut focus = id.to_owned();
    if id == RETURN {
        if let Some(path) = state.nested_prefab_asset.session.as_ref().filter(|session| session.project == state.project_root).map(|session| session.path.clone()) {
            crate::control_actions::inspect_asset(state, path);
            focus = RESCAN.into();
        }
    } else if let Some(root) = id.strip_prefix(LOCATE).and_then(|root| root.parse().ok()) {
        if let Some(source) = session(state).and_then(|session| session.effective.as_ref().ok()).and_then(|(info, _)| info.positions.get(&root)).map(|position| position.child.clone()) {
            let path = me_asset::PrefabAssetIndex::scan(&state.project_root).and_then(|index| index.resolve_strict(source.guid, &source.path).map(|asset| asset.path.clone()));
            match path {
                Ok(path) => { crate::control_actions::inspect_asset(state, path); focus = RETURN.into(); }
                Err(error) => state.log("WARN", error.to_string()),
            }
        }
    } else if id == OPEN {
        match open(state, path) {
            Ok(()) => focus = RESCAN.into(),
            Err(error) => state.log("WARN", error),
        }
    } else if session(state).is_some() {
        if id == CANCEL {
            state.nested_prefab_asset.session = None;
            focus = OPEN.into();
        } else {
            let session = state.nested_prefab_asset.session.as_mut().unwrap();
            let result = match id {
                SAVE => session.workspace.save(),
                RESCAN => Ok(()),
                UNDO => { session.workspace.undo(); Ok(()) }
                REDO => { session.workspace.redo(); Ok(()) }
                _ => stage_action(id, session, &mut focus),
            };
            if (id == SAVE && result.is_ok()) || id == RESCAN {
                let rescan = state.try_reload_prefab_sources(app, None);
                state.refresh_assets();
                let session = state.nested_prefab_asset.session.as_mut().unwrap();
                session.resolve();
                session.message = Some(match rescan {
                    Err(error) if id == SAVE => (format!("Saved Parent Prefab. Scene refresh failed. {error}"), true),
                    Err(error) => (error, true),
                    Ok(()) if id == SAVE => (format!("Saved {}", session.source.path), false),
                    Ok(()) if session.effective.is_err() => ("Source check failed. Workspace edits are preserved.".into(), true),
                    Ok(()) => ("Re-scanned Prefab sources".into(), false),
                });
            } else {
                let session = state.nested_prefab_asset.session.as_mut().unwrap();
                if matches!(id, SAVE | UNDO | REDO | ACCEPT | CONFIRM) || [POSITION, COMPONENT, FIELD].iter().any(|prefix| id.starts_with(prefix)) {
                    session.resolve();
                }
                session.message = result.err().map(|error| (error, true));
            }
        }
    }
    state.prefab_asset_focus = true;
    prefab::focus(state, focus.clone());
    state.prefab_ui.focus_fallbacks = [focus, RESCAN.into(), OPEN.into()].into();
    true
}

fn input_index(state: &EditorState) -> Option<usize> {
    if state.focus_panel != FocusPanel::Inspector || state.open_menu != OpenMenu::None || state.focused_input != FocusedInput::None
        || !editable(state) || session(state)?.form.is_none() { return None; }
    state.prefab_ui.keyboard.as_deref()?.strip_prefix(INPUT)?.parse().ok()
}

pub(crate) fn insert_text(state: &mut EditorState, text: &str) -> bool {
    let Some(index) = input_index(state) else { return false; };
    let form = state.nested_prefab_asset.session.as_mut().unwrap().form.as_mut().unwrap();
    if let Some((_, value)) = form.inputs.get_mut(index) {
        if std::mem::take(&mut form.replace) { value.clear(); }
        value.extend(text.chars().filter(|ch| !ch.is_control()));
    }
    true
}

pub(crate) fn key(input: &EditorKeyInput<'_>, [ctrl, shift, alt]: [bool; 3], state: &mut EditorState, app: &mut App) -> bool {
    if !input.pressed || state.open_menu != OpenMenu::None || state.focused_input != FocusedInput::None || selected(state).is_none()
        || !state.prefab_ui.tab_order.borrow().first().is_some_and(|id| id.starts_with(PREFIX)) { return false; }
    let Some(code) = input.code else { return input.text.is_some_and(|text| insert_text(state, text)); };
    let active = session(state);
    let editing = active.is_some_and(|session| session.form.is_some() || session.removal.is_some());
    let action = match code {
        KeyCode::KeyS if active.is_some() && ctrl && !alt && !shift => SAVE,
        KeyCode::KeyZ if active.is_some() && ctrl && !alt => if shift { REDO } else { UNDO },
        KeyCode::KeyY if active.is_some() && ctrl && !alt && !shift => REDO,
        KeyCode::Escape if active.is_some() && state.focus_panel == FocusPanel::Inspector => if editing { DISMISS } else { CANCEL },
        KeyCode::Tab if !ctrl && !alt => {
            let order = state.prefab_ui.tab_order.borrow();
            let current = prefab_ops::keyboard_target(state).and_then(|target| order.iter().position(|id| id == &target));
            let next = current.map_or(if shift { order.len() - 1 } else { 0 }, |i| if shift { (i + order.len() - 1) % order.len() } else { (i + 1) % order.len() });
            let target = order[next].clone();
            drop(order);
            state.focus_panel = FocusPanel::Inspector;
            state.prefab_asset_focus = true;
            if let Some(form) = state.nested_prefab_asset.session.as_mut().and_then(|session| session.form.as_mut()) { form.replace = true; }
            prefab::focus(state, target);
            return true;
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !ctrl && !shift && !alt && state.focus_panel == FocusPanel::Inspector => {
            if let Some(index) = input_index(state) {
                if code == KeyCode::Space { return insert_text(state, " "); }
                if !input.repeat {
                    let next = format!("{INPUT}{}", index + 1);
                    let target = if state.prefab_ui.tab_order.borrow().contains(&next) { next } else { ACCEPT.into() };
                    state.nested_prefab_asset.session.as_mut().unwrap().form.as_mut().unwrap().replace = true;
                    prefab::focus(state, target);
                }
                return true;
            }
            if !input.repeat && let Some(id) = prefab_ops::keyboard_target(state) { return click(&id, state, app); }
            return true;
        }
        _ => {
            let Some(index) = input_index(state) else { return false; };
            let form = state.nested_prefab_asset.session.as_mut().unwrap().form.as_mut().unwrap();
            let value = &mut form.inputs[index].1;
            match code {
                KeyCode::KeyA if ctrl && !alt => form.replace = true,
                KeyCode::Backspace | KeyCode::Delete if !ctrl && !alt && std::mem::take(&mut form.replace) => value.clear(),
                KeyCode::Backspace | KeyCode::Delete if !ctrl && !alt => { value.pop(); }
                _ if !ctrl && !alt => { if let Some(text) = input.text { insert_text(state, text); } }
                _ => {}
            }
            return true;
        }
    };
    if !input.repeat {
        // Return to Parent can be followed by a shortcut before the next paint.
        // The child's old tab order cannot decide which parent commands are valid.
        if matches!(action, SAVE | UNDO | REDO) { run_action(action, state, app); }
        else { click(action, state, app); }
    }
    true
}

#[cfg(test)]
#[path = "inspector_prefab_nested_asset_tests.rs"]
mod tests;
