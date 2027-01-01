//! Input and mutation handlers for CustomFunction nodes, SubGraph nodes, and SubGraph documents.
use super::{Document, Snapshot, TextField, TextTarget, input};
use crate::keyboard::EditorKeyInput;
use me_asset::surface_shader::graph::{
    CustomFunctionSpec, CustomPort, Kind, MAX_CUSTOM_INPUTS, MAX_SUBGRAPH_INPUTS, Port, SubGraphRef,
};
use me_ui::UiRect;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn make_subgraph_node_kind(doc: &mut Document) -> Kind {
    doc.refresh_available_subgraphs();
    if let Some((guid, path)) = doc.available_subgraphs.first() {
        if let Some(index) = doc.resolver()
            && let Ok(resolved) = index.resolve_subgraph(*guid, path)
        {
            return Kind::SubGraph(resolved.asset.reference(resolved.guid, resolved.path, String::new()));
        }
    }
    Kind::SubGraph(SubGraphRef {
        guid: None,
        path: String::new(),
        name: "SubGraph".into(),
        inputs: Vec::new(),
        output: Port::Rgb,
        hash: String::new(),
    })
}

fn focus_text(doc: &mut Document, target: TextTarget, initial: String) {
    if doc.text_field.as_ref().is_some_and(|f| f.target == target) {
        doc.text_field.as_mut().unwrap().replace = true;
        return;
    }
    if !commit_text(doc) { return; }
    doc.number = None;
    doc.text_field = Some(TextField { target, text: initial, replace: true });
}

pub(super) fn text_dirty(doc: &Document) -> bool {
    let Some(f) = &doc.text_field else { return false };
    let current = match &f.target {
        TextTarget::CustomName => match doc.selected_kind() {
            Some(Kind::Custom(spec)) => Some(spec.name),
            _ => None,
        },
        TextTarget::CustomInputName(i) => match doc.selected_kind() {
            Some(Kind::Custom(spec)) => spec.inputs.get(*i).map(|p| p.name.clone()),
            _ => None,
        },
        TextTarget::CustomExpr => match doc.selected_kind() {
            Some(Kind::Custom(spec)) => Some(spec.expr),
            _ => None,
        },
        TextTarget::SubGraphPath => match doc.selected_kind() {
            Some(Kind::SubGraph(r)) => Some(r.path),
            _ => None,
        },
        TextTarget::SubGraphName => doc.subgraph.as_ref().map(|m| m.name.clone()),
        TextTarget::SubGraphInputName(i) => doc.subgraph.as_ref().and_then(|m| m.inputs.get(*i).map(|p| p.name.clone())),
    };
    let invalid_empty = matches!(
        f.target,
        TextTarget::CustomName | TextTarget::CustomInputName(_) | TextTarget::SubGraphName | TextTarget::SubGraphInputName(_)
    ) && f.text.trim().is_empty();
    invalid_empty || current.is_some_and(|c| c != f.text)
}

pub(super) fn commit_text(doc: &mut Document) -> bool {
    let Some(field) = doc.text_field.as_ref() else { return true };
    match field.target {
        TextTarget::CustomName => {
            if field.text.trim().is_empty() { doc.notice = "Enter a node name.".into(); return false; }
        }
        TextTarget::CustomInputName(_) | TextTarget::SubGraphInputName(_) => {
            if field.text.trim().is_empty() { doc.notice = "Enter an input name.".into(); return false; }
        }
        TextTarget::SubGraphName => {
            if field.text.trim().is_empty() { doc.notice = "Enter a SubGraph name.".into(); return false; }
        }
        TextTarget::CustomExpr | TextTarget::SubGraphPath => {}
    }
    let field = doc.text_field.take().unwrap();
    let before = doc.snapshot();
    match field.target {
        TextTarget::CustomName => {
            let trimmed = field.text.trim().to_owned();
            if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) { spec.name = trimmed; }
        }
        TextTarget::CustomInputName(i) => {
            let trimmed = field.text.trim().to_owned();
            if let Some(Kind::Custom(spec)) = selected_kind_mut(doc)
                && let Some(port) = spec.inputs.get_mut(i)
            {
                port.name = trimmed;
            }
        }
        TextTarget::CustomExpr => {
            if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) { spec.expr = field.text; }
        }
        TextTarget::SubGraphPath => {
            let trimmed = field.text.trim().replace('\\', "/");
            if let Some(Kind::SubGraph(r)) = selected_kind_mut(doc)
                && r.path != trimmed
            {
                r.path = trimmed;
                r.guid = None;
                r.hash.clear();
            }
        }
        TextTarget::SubGraphName => {
            let trimmed = field.text.trim().to_owned();
            if let Some(meta) = &mut doc.subgraph { meta.name = trimmed; }
        }
        TextTarget::SubGraphInputName(i) => {
            let trimmed = field.text.trim().to_owned();
            if let Some(meta) = &mut doc.subgraph
                && let Some(port) = meta.inputs.get_mut(i)
            {
                port.name = trimmed;
            }
        }
    }
    doc.changed_snapshot(before);
    true
}

pub(super) fn handle_key(doc: &mut Document, input: EditorKeyInput<'_>, mods: ModifiersState, clipboard: &str) -> bool {
    let Some(field) = doc.text_field.as_mut() else { return false };
    let shortcut = (mods.control_key() || mods.super_key()) && !mods.alt_key();
    if shortcut {
        match input.code {
            Some(KeyCode::KeyA) => { field.replace = true; return true; }
            Some(KeyCode::KeyV) => {
                if !input.repeat {
                    let pasted = crate::inspector_panel::script_console::paste_text().unwrap_or_else(|| clipboard.to_owned());
                    insert_text(doc, &pasted);
                }
                return true;
            }
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => { commit_text(doc); return true; }
            _ => return false,
        }
    }
    if mods.alt_key() { return true; }
    match input.code {
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            if field.target.multiline() { insert_text(doc, "\n"); } else { commit_text(doc); }
        }
        Some(KeyCode::Tab) => { commit_text(doc); }
        Some(KeyCode::Backspace) => {
            if std::mem::take(&mut field.replace) { field.text.clear(); } else { field.text.pop(); }
        }
        Some(KeyCode::Delete) => {
            if std::mem::take(&mut field.replace) { field.text.clear(); }
        }
        _ => if let Some(chars) = input.text { insert_text(doc, chars); },
    }
    true
}

pub(super) fn insert_text(doc: &mut Document, raw: &str) -> bool {
    let Some(field) = doc.text_field.as_mut() else { return false };
    let multiline = field.target.multiline();
    let cleaned: String = if multiline {
        raw.replace("\r\n", "\n").chars().filter(|&c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
    } else {
        raw.chars().filter(|&c| !c.is_control()).collect()
    };
    if cleaned.is_empty() { return true; }
    let limit = field.target.limit();
    let prev = if field.replace { 0 } else { field.text.len() };
    if cleaned.len() > limit.saturating_sub(prev) {
        doc.notice = format!("Use up to {limit} bytes.");
        return true;
    }
    if std::mem::take(&mut field.replace) { field.text.clear(); }
    field.text.push_str(&cleaned);
    true
}

fn selected_kind_mut(doc: &mut Document) -> Option<&mut Kind> {
    let sel = doc.selection?;
    doc.graph.nodes.iter_mut().find(|n| n.id == sel).map(|n| &mut n.kind)
}

fn unique_port_name(existing: &[CustomPort], prefix: &str) -> String {
    for i in 0..32 {
        let candidate = format!("{prefix}{i}");
        if existing.iter().all(|p| p.name != candidate) { return candidate; }
    }
    format!("{prefix}{}", existing.len())
}

fn prune_mismatched_links(doc: &mut Document) {
    let outputs: Vec<(u32, Option<Port>)> = doc.graph.nodes.iter().map(|n| (n.id, doc.node_output(n))).collect();
    let inputs: Vec<(u32, Vec<Port>)> = doc.graph.nodes.iter().map(|n| (n.id, doc.node_inputs(n).into_iter().map(|(_, p)| p).collect())).collect();
    doc.graph.links.retain(|link| {
        let from_ty = outputs.iter().find(|(id, _)| *id == link.from).and_then(|(_, p)| *p);
        let to_ty = inputs.iter().find(|(id, _)| *id == link.to).and_then(|(_, v)| v.get(usize::from(link.input)).copied());
        from_ty.is_some() && from_ty == to_ty
    });
}

fn apply_custom_preset(doc: &mut Document, idx: usize) {
    let spec = match idx {
        0 => CustomFunctionSpec::remap_preset(),
        1 => CustomFunctionSpec::posterize_preset(),
        2 => CustomFunctionSpec::grayscale_preset(),
        _ => return,
    };
    let before = doc.snapshot();
    if let Some(Kind::Custom(cur)) = selected_kind_mut(doc) {
        *cur = spec;
        prune_mismatched_links(doc);
        doc.changed_snapshot(before);
    }
}

fn bind_subgraph_from_disk(doc: &mut Document, guid: Option<me_base::AssetGuid>, path: &str) {
    let Some(index) = doc.resolver() else {
        doc.fail("Could not scan project SubGraphs.");
        return;
    };
    match index.resolve_subgraph(guid, path) {
        Ok(resolved) => {
            let before = doc.snapshot();
            if let Some(Kind::SubGraph(r)) = selected_kind_mut(doc) {
                *r = resolved.asset.reference(resolved.guid, resolved.path, String::new());
                prune_mismatched_links(doc);
                doc.changed_snapshot(before);
                doc.queue();
            }
        }
        Err(err) => doc.fail(err),
    }
}

pub(super) fn handle_click(doc: &mut Document, name: &str, canvas: Option<UiRect>) -> bool {
    if let Some(target) = text_click_target(doc, name) {
        focus_text(doc, target.0, target.1);
        return true;
    }
    if name == "GraphCustomApply" {
        if commit_text(doc) { doc.queue(); }
        return true;
    }
    if name == "GraphSubRefSync" {
        if !commit_text(doc) { return true; }
        doc.refresh_available_subgraphs();
        let target = match doc.selected_kind() {
            Some(Kind::SubGraph(r)) => Some((r.guid, r.path)),
            _ => None,
        };
        if let Some((guid, path)) = target { bind_subgraph_from_disk(doc, guid, &path); }
        doc.queue();
        return true;
    }
    if !commit_text(doc) { return true; }
    if name == "GraphSubPickPrev" {
        doc.subgraph_pick_page = doc.subgraph_pick_page.saturating_sub(1);
        return true;
    }
    if name == "GraphSubPickNext" {
        let pages = doc.available_subgraphs.len().div_ceil(super::ext_ui::SUBGRAPH_PICK_PAGE).max(1);
        doc.subgraph_pick_page = (doc.subgraph_pick_page + 1).min(pages - 1);
        return true;
    }
    if let Some(idx) = name.strip_prefix("GraphAddSubIn_").and_then(|s| s.parse::<u8>().ok()) {
        if let (Some(meta), Some(rect)) = (&doc.subgraph, canvas)
            && usize::from(idx) < meta.inputs.len()
        {
            input::add(doc, Kind::SubGraphInput(idx), rect);
        }
        return true;
    }
    if handle_subgraph_meta_click(doc, name) { return true; }
    if handle_custom_click(doc, name) { return true; }
    if let Some(idx) = name.strip_prefix("GraphSubPick_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some((guid, path)) = doc.available_subgraphs.get(idx).cloned() {
            bind_subgraph_from_disk(doc, guid, &path);
        }
        return true;
    }
    false
}

fn text_click_target(doc: &Document, name: &str) -> Option<(TextTarget, String)> {
    match name {
        "GraphCustomName" => match doc.selected_kind()? {
            Kind::Custom(spec) => Some((TextTarget::CustomName, spec.name)),
            _ => None,
        },
        "GraphCustomExpr" => match doc.selected_kind()? {
            Kind::Custom(spec) => Some((TextTarget::CustomExpr, spec.expr)),
            _ => None,
        },
        "GraphSubRefPath" => match doc.selected_kind()? {
            Kind::SubGraph(r) => Some((TextTarget::SubGraphPath, r.path)),
            _ => None,
        },
        "GraphSubName" => Some((TextTarget::SubGraphName, doc.subgraph.as_ref()?.name.clone())),
        _ => {
            if let Some(i) = name.strip_prefix("GraphCustomInName_").and_then(|s| s.parse::<usize>().ok()) {
                let Kind::Custom(spec) = doc.selected_kind()? else { return None };
                return Some((TextTarget::CustomInputName(i), spec.inputs.get(i)?.name.clone()));
            }
            if let Some(i) = name.strip_prefix("GraphSubInName_").and_then(|s| s.parse::<usize>().ok()) {
                let meta = doc.subgraph.as_ref()?;
                return Some((TextTarget::SubGraphInputName(i), meta.inputs.get(i)?.name.clone()));
            }
            None
        }
    }
}

fn handle_subgraph_meta_click(doc: &mut Document, name: &str) -> bool {
    if !doc.is_subgraph() { return false; }
    let before: Snapshot = doc.snapshot();
    match name {
        "GraphSubOutType" => {
            if let Some(meta) = &mut doc.subgraph { meta.output = meta.output.next(); }
            prune_mismatched_links(doc);
            doc.changed_snapshot(before);
            true
        }
        "GraphSubAddInput" => {
            if let Some(meta) = &mut doc.subgraph && meta.inputs.len() < MAX_SUBGRAPH_INPUTS {
                let name = unique_port_name(&meta.inputs, "in_");
                meta.inputs.push(CustomPort { name, port: Port::Float });
                doc.changed_snapshot(before);
            }
            true
        }
        _ => {
            if let Some(i) = name.strip_prefix("GraphSubInType_").and_then(|s| s.parse::<usize>().ok()) {
                if let Some(meta) = &mut doc.subgraph && let Some(p) = meta.inputs.get_mut(i) {
                    p.port = p.port.next();
                    prune_mismatched_links(doc);
                    doc.changed_snapshot(before);
                }
                return true;
            }
            if let Some(i) = name.strip_prefix("GraphSubInDel_").and_then(|s| s.parse::<usize>().ok()) {
                if let Some(meta) = &mut doc.subgraph && i < meta.inputs.len() {
                    meta.inputs.remove(i);
                    let target = i as u8;
                    let removed: Vec<u32> = doc.graph.nodes.iter().filter_map(|n| (n.kind == Kind::SubGraphInput(target)).then_some(n.id)).collect();
                    doc.graph.nodes.retain(|n| !removed.contains(&n.id));
                    doc.graph.links.retain(|l| !removed.contains(&l.from) && !removed.contains(&l.to));
                    for node in &mut doc.graph.nodes {
                        if let Kind::SubGraphInput(idx) = &mut node.kind && *idx > target { *idx -= 1; }
                    }
                    if doc.selection.is_some_and(|sel| removed.contains(&sel)) { doc.select(None); }
                    doc.changed_snapshot(before);
                }
                return true;
            }
            false
        }
    }
}

fn handle_custom_click(doc: &mut Document, name: &str) -> bool {
    if name == "GraphCustomOutput" {
        let before = doc.snapshot();
        if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) {
            spec.output = spec.output.next();
            prune_mismatched_links(doc);
            doc.changed_snapshot(before);
        }
        return true;
    }
    if let Some(i) = name.strip_prefix("GraphCustomPreset_").and_then(|s| s.parse::<usize>().ok()) {
        apply_custom_preset(doc, i);
        return true;
    }
    if name == "GraphCustomAddInput" {
        let before = doc.snapshot();
        if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) && spec.inputs.len() < MAX_CUSTOM_INPUTS {
            let pname = unique_port_name(&spec.inputs, "in_");
            spec.inputs.push(CustomPort { name: pname, port: Port::Float });
            doc.changed_snapshot(before);
        }
        return true;
    }
    if let Some(i) = name.strip_prefix("GraphCustomInType_").and_then(|s| s.parse::<usize>().ok()) {
        let before = doc.snapshot();
        if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) && let Some(p) = spec.inputs.get_mut(i) {
            p.port = p.port.next();
            prune_mismatched_links(doc);
            doc.changed_snapshot(before);
        }
        return true;
    }
    if let Some(i) = name.strip_prefix("GraphCustomInDel_").and_then(|s| s.parse::<usize>().ok()) {
        let Some(sel) = doc.selection else { return true };
        let before = doc.snapshot();
        let removed = if let Some(Kind::Custom(spec)) = selected_kind_mut(doc) && i < spec.inputs.len() {
            spec.inputs.remove(i);
            true
        } else {
            false
        };
        if removed {
            let idx = i as u8;
            doc.graph.links.retain(|l| l.to != sel || l.input != idx);
            for link in &mut doc.graph.links {
                if link.to == sel && link.input > idx { link.input -= 1; }
            }
            doc.changed_snapshot(before);
        }
        return true;
    }
    false
}
