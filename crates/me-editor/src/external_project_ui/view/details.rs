use super::*;
use std::borrow::Cow;

enum DetailRow {
    Value { id: String, title: String, value: String },
    Component { index: usize, title: String, selected: bool },
    Reference { index: usize, property: String, value: String, target: Option<String> },
}

fn value(id: impl Into<String>, title: impl Into<String>, value: impl Into<String>) -> DetailRow {
    DetailRow::Value { id: id.into(), title: title.into(), value: value.into() }
}

fn selected_details(ui: &State) -> Vec<DetailRow> {
    if let Some(Selection::Asset(id)) = &ui.selected {
        let Some(asset) = ui.session().and_then(|session| session.data.assets.entries().iter().find(|asset| &asset.id == id)) else { return Vec::new(); };
        return vec![value("ExternalAssetPath", "Path", &asset.path), value("ExternalAssetKind", "Type", &asset.kind),
            value("ExternalAssetIdentity", "ID", &asset.id), value("ExternalAssetUuid", "UUID", asset.uuid.as_deref().unwrap_or("—"))];
    }
    let Some(scene) = ui.scene() else { return Vec::new(); };
    let component = match &ui.selected { Some(Selection::Component(id)) => scene.components.iter().find(|component| &component.id == id), _ => None };
    let node = match &ui.selected {
        Some(Selection::Node(id)) => scene.nodes.iter().find(|node| &node.id == id),
        _ => component.and_then(|component| scene.node(component.node_index)),
    };
    let Some(node) = node else {
        return vec![value("ExternalSelectedScene", "Scene", &scene.path), value("ExternalSceneId", "ID", &scene.id)];
    };
    let mut rows = Vec::new();
    if let Some(component) = component {
        let index = component.object_index;
        rows.push(DetailRow::Component { index, title: component.display_name.clone(), selected: true });
        rows.push(value("ExternalComponentType", "Type", &component.raw_type));
        rows.push(value("ExternalComponentSupport", "Support", component.support));
        rows.push(value("ExternalComponentEnabled", "Enabled", component.enabled.to_string()));
        if let Some(path) = &component.script_path { rows.push(value("ExternalScriptPath", "Script", path)); }
        if let Some(fields) = scene.objects.get(index).and_then(serde_json::Value::as_object) {
            for (property, raw) in fields {
                rows.push(value(format!("ExternalField_{property}"), property, raw.to_string()));
            }
        }
        if let Some(field) = &ui.targeted_field && !rows.iter().any(|row| matches!(row, DetailRow::Value { id, .. } if id == &format!("ExternalField_{field}"))) {
            let raw = scene.references.iter().find(|reference| reference.owner_id == component.id && &reference.property_path == field).map(|reference| reference.raw_token.to_string());
            if let Some(raw) = raw { rows.insert(1, value(format!("ExternalField_{field}"), field, raw)); }
        }
    }
    rows.extend([
        value("ExternalNodePath", "Node", scene.node_path(node.object_index).unwrap_or_else(|| node.name.clone())),
        value("ExternalNodeIdentity", "ID", &node.id),
        value("ExternalNodeActive", "Active", node.active_in_hierarchy.to_string()),
        value("ExternalNodePosition", "Position", format!("{:?}", node.position)),
        value("ExternalNodeRotation", "Rotation (Quaternion)", format!("{:?}", node.rotation)),
        value("ExternalNodeScale", "Scale", format!("{:?}", node.scale)),
        value("ExternalNodeLayer", "Layer", node.layer.to_string()),
    ]);
    for &index in &node.components {
        if let Some(item) = scene.component(index) && component.is_none_or(|selected| item.object_index != selected.object_index) {
            rows.push(DetailRow::Component { index, title: format!("{} · {}", item.display_name, item.support), selected: false });
        }
    }
    rows
}

pub(super) fn details(ui: &mut Ui<'_>, parent: UiNodeId, rect: Rect, heading: bool) {
    let [_, _, width, height] = rect;
    let panel = ui.panel(parent, "ExternalDetails", rect, pk::SIDE, true);
    let reference_mode = ui.ui().references;
    let offset = if heading && ui.ui().link.is_some() {
        let w=(width-16.0)/3.0;
        ui.button(panel,"LinkEditTab","Edit",[4.0,3.0,w,28.0],ui.ui().editing_link());
        ui.button(panel,"ExternalDetailMode","Details",[8.0+w,3.0,w,28.0],!reference_mode&&!ui.ui().editing_link());
        ui.button(panel,"ExternalReferenceMode","References",[12.0+2.0*w,3.0,w,28.0],reference_mode);
        TITLE
    } else if heading {
        ui.button(panel, "ExternalDetailMode", "Details", [4.0, 3.0, width * 0.5 - 6.0, 28.0], !reference_mode);
        ui.button(panel, "ExternalReferenceMode", "References", [width * 0.5 + 2.0, 3.0, width * 0.5 - 6.0, 28.0], reference_mode);
        TITLE
    } else { 0.0 };
    let list = ui.panel(panel, "ExternalDetailsList", [0.0, offset, width, height - offset], pk::SIDE, true);
    if ui.ui().editing_link() {
        linked::inspector(ui,list,width,height-offset);
        return;
    }
    let row_height = if reference_mode { 3.0 * ROW } else { ROW };
    let page = ui.ui().pages.details;
    let target = ui.ui().targeted_field.as_ref().map(|field| format!("ExternalField_{field}"));
    let (rows, total, start, count) = if reference_mode {
        let start = page;
        let Some(data) = references(ui.ui(), start) else {
            ui.label(list, "ExternalDetailsEmpty", "Select an asset or scene object", [PAD, 4.0, width - 2.0 * PAD, ROW], pk::MUTED, 12.0);
            return;
        };
        let total = start + data.items.len() + usize::from(data.next_cursor.is_some());
        let capacity = visible(total, start, height - offset, ROW, row_height).1;
        let rows: Vec<_> = data.items.into_iter().take(capacity).enumerate().map(|(i, reference)| {
            let expected = reference.expected_type.as_deref().unwrap_or("Any type");
            let owner = ui.ui().scene().and_then(|scene| scene.components.iter().find(|component| component.id == reference.owner_id))
                .map_or(reference.owner_id.as_str(), |component| component.display_name.as_str());
            let status = match reference.status {
                "resolved" => "Resolved", "empty" => "Empty", "missing" => "Missing", "ambiguous" => "Ambiguous",
                "unsupported" => "Unsupported", _ => "Invalid",
            };
            let target = if reference.candidates.is_empty() {
                reference.target_path.as_ref().or(reference.target_id.as_ref()).cloned()
            } else {
                Some(reference.candidates.iter().map(|item| format!("{} · {} · {}", item.path, item.metadata_field, item.id)).collect::<Vec<_>>().join("\n"))
            };
            DetailRow::Reference { index: start + i, property: format!("{owner}.{} · {expected}", reference.property_path),
                value: format!("{status} · {}", reference.raw_token), target }
        }).collect();
        let count = rows.len();
        (rows, total, start, count)
    } else {
        let rows = selected_details(ui.ui());
        let total = rows.len();
        let focused = target.as_ref().filter(|id| *id == &ui.ui().focus)
            .and_then(|target| rows.iter().position(|row| matches!(row, DetailRow::Value { id, .. } if id == target)));
        let (start, count) = visible(total, focused.unwrap_or(page), height - offset, ROW, row_height);
        (rows.into_iter().skip(start).take(count).collect(), total, start, count)
    };
    if total == 0 {
        ui.label(list, "ExternalDetailsEmpty", if reference_mode { "No references for this selection" } else { "Select an asset or scene object" }, [PAD, 4.0, width - 2.0 * PAD, ROW], pk::MUTED, 12.0);
    }
    for (row, detail) in rows.into_iter().enumerate() {
        let y = row as f32 * row_height;
        match detail {
            DetailRow::Value { id, title, value } => {
                let rect = [0.0, y, width - 8.0, ROW];
                let selected = target.as_ref() == Some(&id);
                if matches!(id.as_str(), "ExternalAssetPath" | "ExternalSelectedScene" | "ExternalScriptPath" | "ExternalNodePath") {
                    ui.copy_path(list, &id, &title, &value, rect, selected);
                } else {
                    ui.copy(list, &id, &title, &value, rect, selected);
                }
            }
            DetailRow::Component { index, title, selected } => { ui.row(list, &format!("ExternalComponent_{index}"), title, [0.0, y, width - 8.0, ROW], selected, pk::INFO); }
            DetailRow::Reference { index, property, value, target } => {
                let resolved = value.starts_with("Resolved");
                ui.copy(list, &format!("ExternalReferenceField_{index}"), &property, &value, [0.0, y, width - 8.0, ROW], false);
                let extra = usize::from(target.is_some()) as f32 * ROW;
                if let Some(target) = target {
                    ui.copy(list, &format!("ExternalReferenceTarget_{index}"), if resolved { "Target" } else { "Candidates" }, &target, [0.0, y + ROW, width - 8.0, ROW], false);
                }
                let button_width = ((width - 2.0 * PAD - 6.0) * 0.5).min(109.0);
                ui.button(list, &format!("ExternalSource_{index}"), "Locate Source", [PAD, y + ROW + extra, button_width, ROW], false);
                if resolved { ui.button(list, &format!("ExternalTarget_{index}"), "Reveal Target", [PAD + button_width + 6.0, y + ROW + extra, button_width, ROW], false); }
            }
        }
    }
    if start + count < total { ui.row(list, "ExternalDetailsMore", "More…", [5.0, count as f32 * row_height, width - 13.0, ROW], false, pk::INFO); }
    ui.scroll_bar(list, "ExternalDetailsScroll", width, height - offset, total, start, count);
}

pub(super) fn report(ui: &mut Ui<'_>, parent: UiNodeId, rect: Rect, probe_only: bool) {
    let [_, _, width, height] = rect;
    let panel = ui.panel(parent, "ExternalReport", rect, pk::CANVAS, true);
    let state = &ui.state.external_projects;
    let report = if probe_only {
        state.blocked.as_ref().map(|(_, probe)| Cow::Owned(probe.report()))
    } else {
        state.session_report.as_ref().map(Cow::Borrowed)
    };
    let Some(report) = report else { return; };
    let title = format!("{} · {} · {} error · {} warning · {} info", report.status, report.adapter_id.unwrap_or("No adapter"), report.counts.error, report.counts.warning, report.counts.info);
    ui.label(panel, "ExternalReportSummary", title, [8.0, 4.0, width - 129.0, ROW], pk::HI, 13.0);
    ui.button(panel, "ExternalExport", "Export JSON…", [width - 117.0, 4.0, 109.0, 28.0], false);
    let modes = report.capabilities.iter().map(|(name, state)| format!("{name} {state}")).collect::<Vec<_>>().join(" · ");
    let header = if probe_only { report.stage.into() } else { format!("{} · Snapshot {}", report.stage, report.generation) };
    let version = format!("{} · {} · {}", report.version_field.unwrap_or("Version"), version_text(report.version.as_ref()), report.source_fingerprint.as_deref().unwrap_or("Fingerprint unavailable"));
    ui.copy(panel, "ExternalReportVersion", &header, &version, [0.0, 32.0, width - 8.0, ROW], false);
    ui.copy(panel, "ExternalReportCapabilities", if report.incomplete { "Report incomplete" } else { "Capabilities" }, &modes, [0.0, 58.0, width - 8.0, ROW], false);
    for (i, filter) in ["all", "info", "warning", "error"].into_iter().enumerate() {
        let label = ["All", "Info", "Warnings", "Errors"][i];
        ui.button(panel, &format!("ExternalSeverity_{filter}"), label, [8.0 + i as f32 * 77.0, 87.0, 72.0, 25.0], ui.ui().report_filter == filter);
    }
    let issues = ui.ui().report_issues();
    let no_issues = issues.is_empty();
    let selected = ui.ui().report_index.and_then(|index| issues.get(index)).cloned();
    let filtered: Vec<_> = issues.iter().enumerate().filter(|(_, issue)| ui.ui().report_filter == "all" || issue.severity == ui.ui().report_filter).collect();
    let list_height = (height - if selected.is_some() { 277.0 } else { 149.0 }).max(40.0);
    let (start, count) = visible(filtered.len(), ui.ui().pages.report, list_height, ROW, ROW);
    let total = filtered.len();
    let rows: Vec<_> = filtered.into_iter().skip(start).take(count).map(|(index, issue)| (index, issue.clone())).collect();
    let list = ui.panel(panel, "ExternalReportList", [0.0, 118.0, width, list_height], pk::SIDE, true);
    for (row, (index, issue)) in rows.into_iter().enumerate() {
        let tone = match issue.severity { "error" => pk::ERR, "warning" => pk::WARN, _ => pk::INFO };
        let glyph = match issue.severity { "error" => "×", "warning" => "!", _ => "·" };
        ui.row(list, &format!("ExternalIssue_{index}"), format!("{glyph}  {} · {}", issue.severity, describe_issue(&issue)), [0.0, row as f32 * ROW, width - 9.0, ROW], ui.ui().report_index == Some(index), tone);
    }
    if total == 0 {
        ui.label(list, "ExternalReportEmpty", if no_issues { "No compatibility issues" } else { "No matching issues" }, [PAD, 4.0, width - 2.0 * PAD, ROW], pk::MUTED, 12.0);
    }
    if start + count < total { ui.row(list, "ExternalReportMore", "More issues…", [5.0, count as f32 * ROW, width - 13.0, ROW], false, pk::INFO); }
    ui.scroll_bar(list, "ExternalIssueScroll", width, list_height, total, start, count);
    if let Some(issue) = selected {
        let y = 121.0 + list_height;
        ui.copy(panel, "ExternalIssuePath", issue.code, &issue.path, [0.0, y, width - 8.0, ROW], false);
        let object = issue.object_id.as_deref().unwrap_or("—");
        let location = ui.ui().session().and_then(|session| {
            let scene = session.data.scenes.iter().find(|scene| scene.path == issue.path)?;
            if let Some(component) = scene.components.iter().find(|component| component.id == object) {
                return scene.node_path(component.node_index).map(|path| format!("{path} · {}", component.raw_type));
            }
            scene.nodes.iter().find(|node| node.id == object).and_then(|node| scene.node_path(node.object_index))
        });
        ui.copy(panel, "ExternalIssueObject", "Object", location.as_deref().unwrap_or(object), [0.0, y + ROW, width - 8.0, ROW], false);
        let raw = issue.raw_token.as_ref().map_or_else(|| "—".into(), serde_json::Value::to_string);
        ui.copy(panel, "ExternalIssueProperty", issue.property_path.as_deref().unwrap_or("Field"), &raw, [0.0, y + 2.0 * ROW, width - 8.0, ROW], false);
        ui.copy(panel, "ExternalIssueReason", "Reason", issue.message.as_deref().unwrap_or(issue.code), [0.0, y + 3.0 * ROW, width - 8.0, ROW], false);
        if !probe_only && !issue.path.is_empty() { ui.button(panel, "ExternalLocate", "Locate", [8.0, y + 4.0 * ROW, 72.0, 26.0], false); }
    }
    if let Some(notice) = ui.ui().notice.clone() { ui.copy(panel, "ExternalReportNotice", "", &notice, [0.0, height - 28.0, width - 8.0, ROW], false); }
}
