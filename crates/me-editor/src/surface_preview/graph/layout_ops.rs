//! Multi-selection, grid snap, copy/paste/duplicate, Group framing, StickyNotes, and Auto Layout.
use super::{Document, MAX_NODES, view};
use me_asset::surface_shader::graph::{GraphGroup, Link, Node, StickyNote};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub(super) const GRID_SNAP: f32 = 16.0;
const GROUP_PAD_X: f32 = 24.0;
const GROUP_PAD_TOP: f32 = 38.0;
const GROUP_PAD_BOTTOM: f32 = 20.0;
const LAYOUT_COL_GAP: f32 = 240.0;
const LAYOUT_ROW_GAP: f32 = 36.0;

#[derive(Clone, Debug)]
pub(super) struct SubgraphClipboard {
    nodes: Vec<Node>,
    links: Vec<Link>,
}

pub(super) fn snap_pos(pos: [f32; 2], snap: bool) -> [f32; 2] {
    if !snap {
        return pos;
    }
    [(pos[0] / GRID_SNAP).round() * GRID_SNAP, (pos[1] / GRID_SNAP).round() * GRID_SNAP]
}

pub(super) fn is_selected(doc: &Document, id: u32) -> bool {
    doc.selection == Some(id) || doc.selected_nodes.contains(&id)
}

pub(super) fn sync_single_select(doc: &mut Document, id: Option<u32>) {
    doc.selected_nodes.clear();
    if let Some(id) = id {
        doc.selected_nodes.insert(id);
    }
    doc.selection = id;
}

pub(super) fn toggle_select(doc: &mut Document, id: u32) {
    doc.number = None;
    doc.text_field = None;
    if doc.selected_nodes.contains(&id) {
        doc.selected_nodes.remove(&id);
        if doc.selection == Some(id) {
            doc.selection = doc.selected_nodes.iter().copied().next();
        }
    } else {
        doc.selected_nodes.insert(id);
        doc.selection = Some(id);
    }
}

pub(super) fn selected_ids(doc: &Document) -> Vec<u32> {
    let mut ids: Vec<u32> = doc
        .graph
        .nodes
        .iter()
        .filter(|n| is_selected(doc, n.id))
        .map(|n| n.id)
        .collect();
    if ids.is_empty() {
        if let Some(sel) = doc.selection {
            ids.push(sel);
        }
    }
    ids
}

fn next_node_id(existing: &HashSet<u32>, start: &mut u32) -> Option<u32> {
    for _ in 0..(MAX_NODES as u32 + 64) {
        let candidate = *start;
        *start = start.saturating_add(1).max(1);
        if candidate != 0 && !existing.contains(&candidate) {
            return Some(candidate);
        }
    }
    (1..=u32::MAX).find(|id| !existing.contains(id))
}

pub(super) fn copy_selected(doc: &mut Document) -> usize {
    let ids: HashSet<u32> = selected_ids(doc).into_iter().collect();
    if ids.is_empty() {
        return 0;
    }
    let nodes: Vec<Node> = doc.graph.nodes.iter().filter(|n| ids.contains(&n.id)).cloned().collect();
    let links: Vec<Link> = doc
        .graph
        .links
        .iter()
        .filter(|l| ids.contains(&l.from) && ids.contains(&l.to))
        .copied()
        .collect();
    let count = nodes.len();
    doc.clipboard = Some(SubgraphClipboard { nodes, links });
    doc.notice = format!("Copied {count} node(s)");
    count
}

pub(super) fn paste_clipboard(doc: &mut Document, offset: [f32; 2]) -> Vec<u32> {
    let Some(clip) = doc.clipboard.clone() else {
        return Vec::new();
    };
    if clip.nodes.is_empty() {
        return Vec::new();
    }
    if doc.graph.nodes.len() + clip.nodes.len() > MAX_NODES {
        doc.fail(format!("Paste exceeds the {MAX_NODES}-node limit."));
        return Vec::new();
    }
    let before = doc.graph.clone();
    let mut existing: HashSet<u32> = doc.graph.nodes.iter().map(|n| n.id).collect();
    let mut cursor = existing.iter().copied().max().unwrap_or(0).saturating_add(1).max(1);
    let mut remap = HashMap::with_capacity(clip.nodes.len());
    let mut created = Vec::with_capacity(clip.nodes.len());
    for node in &clip.nodes {
        let Some(new_id) = next_node_id(&existing, &mut cursor) else { continue };
        existing.insert(new_id);
        remap.insert(node.id, new_id);
        let at = snap_pos([node.at[0] + offset[0], node.at[1] + offset[1]], doc.snap_to_grid);
        doc.graph.nodes.push(Node { id: new_id, at, kind: node.kind.clone() });
        created.push(new_id);
    }
    for link in &clip.links {
        if let (Some(&from), Some(&to)) = (remap.get(&link.from), remap.get(&link.to)) {
            doc.graph.links.push(Link { from, to, input: link.input });
        }
    }
    doc.selected_nodes = created.iter().copied().collect();
    doc.selection = created.first().copied();
    doc.changed(before);
    doc.notice = format!("Pasted {} node(s)", created.len());
    created
}

pub(super) fn duplicate_selected(doc: &mut Document) -> Vec<u32> {
    let saved = doc.clipboard.clone();
    if copy_selected(doc) == 0 {
        return Vec::new();
    }
    let created = paste_clipboard(doc, [32.0, 32.0]);
    doc.clipboard = saved;
    created
}

pub(super) fn group_selected(doc: &mut Document) -> Option<u32> {
    let ids = selected_ids(doc);
    if ids.is_empty() {
        doc.notice = "Select nodes before grouping (Ctrl+G).".into();
        return None;
    }
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for node in doc.graph.nodes.iter().filter(|n| ids.contains(&n.id)) {
        min[0] = min[0].min(node.at[0]);
        min[1] = min[1].min(node.at[1]);
        max[0] = max[0].max(node.at[0] + view::NODE_W);
        max[1] = max[1].max(node.at[1] + view::node_height(doc, node));
    }
    if !min[0].is_finite() {
        return None;
    }
    let id = doc.graph.groups.iter().map(|g| g.id).max().unwrap_or(0).saturating_add(1).max(1);
    let palette = [
        [0.24, 0.50, 0.80],
        [0.22, 0.62, 0.48],
        [0.72, 0.46, 0.24],
        [0.54, 0.36, 0.72],
    ];
    let color = palette[(id as usize - 1) % palette.len()];
    let before = doc.graph.clone();
    doc.graph.groups.push(GraphGroup {
        id,
        title: format!("Group {id}"),
        color,
        at: [min[0] - GROUP_PAD_X, min[1] - GROUP_PAD_TOP],
        size: [
            (max[0] - min[0]) + GROUP_PAD_X * 2.0,
            (max[1] - min[1]) + GROUP_PAD_TOP + GROUP_PAD_BOTTOM,
        ],
    });
    doc.changed_layout(before);
    doc.notice = format!("Created Group {id}");
    Some(id)
}

pub(super) fn group_members(doc: &Document, group: &GraphGroup) -> Vec<(u32, [f32; 2])> {
    let gx0 = group.at[0];
    let gy0 = group.at[1];
    let gx1 = gx0 + group.size[0];
    let gy1 = gy0 + group.size[1];
    doc.graph
        .nodes
        .iter()
        .filter(|n| {
            let cx = n.at[0] + view::NODE_W * 0.5;
            let cy = n.at[1] + view::node_height(doc, n) * 0.5;
            cx >= gx0 && cx <= gx1 && cy >= gy0 && cy <= gy1
        })
        .map(|n| (n.id, n.at))
        .collect()
}

pub(super) fn add_sticky_note(doc: &mut Document, world_pos: [f32; 2]) -> u32 {
    let id = doc.graph.notes.iter().map(|n| n.id).max().unwrap_or(0).saturating_add(1).max(1);
    let before = doc.graph.clone();
    doc.graph.notes.push(StickyNote {
        id,
        title: "Note".into(),
        body: "Double-check shader parameters here.".into(),
        at: snap_pos(world_pos, doc.snap_to_grid),
        size: [190.0, 96.0],
    });
    doc.changed_layout(before);
    id
}

/// Layered left-to-right topological DAG layout with barycenter row ordering.
/// Layout-only: triggers 0 shader recompiles.
pub(super) fn auto_layout(doc: &mut Document) {
    if doc.graph.nodes.is_empty() {
        return;
    }
    let before = doc.graph.clone();
    let mut in_deg: HashMap<u32, usize> = doc.graph.nodes.iter().map(|n| (n.id, 0)).collect();
    let mut outgoing: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut incoming: HashMap<u32, Vec<u32>> = HashMap::new();
    for link in &doc.graph.links {
        if in_deg.contains_key(&link.from) && in_deg.contains_key(&link.to) {
            *in_deg.get_mut(&link.to).unwrap() += 1;
            outgoing.entry(link.from).or_default().push(link.to);
            incoming.entry(link.to).or_default().push(link.from);
        }
    }
    let mut layer: HashMap<u32, usize> = doc.graph.nodes.iter().map(|n| (n.id, 0)).collect();
    let mut queue: VecDeque<u32> = in_deg.iter().filter(|(_, d)| **d == 0).map(|(id, _)| *id).collect();
    let mut visited = HashSet::new();
    while let Some(u) = queue.pop_front() {
        visited.insert(u);
        let next_layer = layer[&u] + 1;
        if let Some(children) = outgoing.get(&u) {
            for &v in children {
                let entry = layer.get_mut(&v).unwrap();
                *entry = (*entry).max(next_layer);
                let deg = in_deg.get_mut(&v).unwrap();
                *deg = deg.saturating_sub(1);
                if *deg == 0 {
                    queue.push_back(v);
                }
            }
        }
    }
    let max_seen = layer.values().copied().max().unwrap_or(0);
    for node in &doc.graph.nodes {
        if !visited.contains(&node.id) {
            layer.insert(node.id, max_seen);
        }
    }
    // Pin output/master nodes to the rightmost column.
    let final_layer = layer.values().copied().max().unwrap_or(0);
    for node in &doc.graph.nodes {
        if doc.node_output(node).is_none() {
            layer.insert(node.id, final_layer);
        }
    }
    let mut columns: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for node in &doc.graph.nodes {
        columns.entry(layer[&node.id]).or_default().push(node.id);
    }
    let heights: HashMap<u32, f32> = doc.graph.nodes.iter().map(|n| (n.id, view::node_height(doc, n))).collect();
    let mut assigned_y: HashMap<u32, f32> = HashMap::new();
    let mut new_pos: HashMap<u32, [f32; 2]> = HashMap::new();
    for (col_idx, ids) in &mut columns {
        ids.sort_by(|a, b| {
            let avg = |id: u32| -> f32 {
                let Some(parents) = incoming.get(&id) else { return 0.0 };
                let ys: Vec<f32> = parents.iter().filter_map(|p| assigned_y.get(p).copied()).collect();
                if ys.is_empty() { 0.0 } else { ys.iter().sum::<f32>() / ys.len() as f32 }
            };
            avg(*a).total_cmp(&avg(*b)).then_with(|| a.cmp(b))
        });
        let x = 40.0 + *col_idx as f32 * LAYOUT_COL_GAP;
        let mut y = 40.0;
        for &id in ids.iter() {
            let pos = snap_pos([x, y], doc.snap_to_grid);
            new_pos.insert(id, pos);
            assigned_y.insert(id, pos[1]);
            y += heights.get(&id).copied().unwrap_or(72.0) + LAYOUT_ROW_GAP;
        }
    }
    for node in &mut doc.graph.nodes {
        if let Some(&pos) = new_pos.get(&node.id) {
            node.at = pos;
        }
    }
    doc.changed_layout(before);
    doc.notice = "Applied layered auto-layout".into();
}
