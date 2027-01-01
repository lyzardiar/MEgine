//! Layout-neutral visual fast paths and reusable rooted `UiTree` subtree snapshots.

use super::style::LayoutStyle;
use super::{LayoutEngine, UiNodeId, UiPaintBand, UiStyle, UiTree, WidgetKind, update_solver_style};
use me_base::FxHashMap;

/// Serialized representation of a single node within a [`UiSubtreeSnapshot`].
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotNode {
    pub name: String,
    pub kind: WidgetKind,
    pub style: UiStyle,
    pub accessible_label: Option<String>,
    pub tooltip: Option<String>,
    pub paint_bands: std::ops::Range<usize>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// Preorder-flattened snapshot of a rooted `UiTree` subtree that can be spliced
/// back into any `UiTree` with remapped handles and preserved metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiSubtreeSnapshot {
    nodes: Vec<SnapshotNode>,
    layout_styles: Vec<LayoutStyle>,
    relative_edges: Vec<(usize, usize)>,
    paint_bands: Vec<UiPaintBand>,
    slider_marks: Vec<(usize, usize, usize, f32)>,
    inline_edit_marks: Vec<(usize, f32)>,
}

impl UiSubtreeSnapshot {
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn nodes(&self) -> &[SnapshotNode] {
        &self.nodes
    }
}

impl UiTree {
    /// Attach hover tooltip text without dirtying `name_index` or queuing layout style checks.
    pub fn set_tooltip(&mut self, id: UiNodeId, text: impl Into<String>) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.tooltip = Some(text.into());
        }
    }

    /// Return the hover tooltip text attached to `id`, if any.
    pub fn tooltip(&self, id: UiNodeId) -> Option<&str> {
        self.nodes.get(id).and_then(|node| node.tooltip.as_deref())
    }

    /// Mutate only non-layout visual fields in-place without setting `name_index_dirty`
    /// or pushing into `pending_style_checks` (layout-neutral fast path).
    pub fn set_visual_style(
        &mut self,
        id: UiNodeId,
        fill_color: Option<[f32; 4]>,
        border_color: Option<[f32; 4]>,
        corner_radius: Option<f32>,
        text_color: Option<[f32; 4]>,
    ) {
        if let Some(node) = self.nodes.get_mut(id) {
            if let Some(color) = fill_color {
                node.style.fill_color = color;
            }
            if let Some(color) = border_color {
                node.style.border_color = color;
            }
            if let Some(radius) = corner_radius {
                node.style.corner_radius = radius;
            }
            if let Some(color) = text_color {
                node.style.text_color = color;
            }
        }
    }

    /// Replace a node's style, skipping `pending_style_checks`, `name_index_dirty`,
    /// and solver updates when the layout-relevant subset is unchanged.
    pub fn set_node_visual_style(&mut self, id: UiNodeId, style: UiStyle) {
        if let Some(node) = self.nodes.get_mut(id) {
            let before = LayoutStyle::from(&node.style);
            let after = LayoutStyle::from(&style);
            node.style = style;
            if before != after {
                node.layout_dirty = true;
                if !node.pending_style_check {
                    update_solver_style(&mut self.layout, node.solver, after);
                    #[cfg(test)]
                    {
                        self.solver_style_updates += 1;
                    }
                }
            }
        }
    }

    /// Capture a rooted subtree into a preorder-flattened [`UiSubtreeSnapshot`].
    pub fn snapshot_subtree(&self, root: UiNodeId) -> Option<UiSubtreeSnapshot> {
        self.nodes.get(root)?;
        let mut nodes: Vec<SnapshotNode> = Vec::new();
        let mut layout_styles: Vec<LayoutStyle> = Vec::new();
        let mut paint_bands: Vec<UiPaintBand> = Vec::new();
        let mut index_of: FxHashMap<UiNodeId, usize> = FxHashMap::default();
        let mut stack: Vec<(UiNodeId, Option<usize>)> = vec![(root, None)];
        while let Some((id, parent_idx)) = stack.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if index_of.contains_key(&id) {
                continue;
            }
            let my_idx = nodes.len();
            index_of.insert(id, my_idx);
            if let Some(parent) = parent_idx {
                nodes[parent].children.push(my_idx);
            }
            let band_start = paint_bands.len();
            if !node.paint_bands.is_empty() {
                paint_bands.extend_from_slice(&self.paint_bands[node.paint_bands.clone()]);
            }
            let band_range = band_start..paint_bands.len();
            layout_styles.push(LayoutStyle::from(&node.style));
            nodes.push(SnapshotNode {
                name: node.name.clone(),
                kind: node.kind.clone(),
                style: node.style,
                accessible_label: node.accessible_label.clone(),
                tooltip: node.tooltip.clone(),
                paint_bands: band_range,
                parent: parent_idx,
                children: Vec::with_capacity(node.children.len()),
            });
            for &child in node.children.iter().rev() {
                stack.push((child, Some(my_idx)));
            }
        }

        let mut relative_edges = Vec::with_capacity(nodes.len().saturating_sub(1));
        for (idx, sn) in nodes.iter().enumerate() {
            for &child_idx in &sn.children {
                relative_edges.push((idx, child_idx));
            }
        }

        let mut slider_marks = Vec::new();
        for &(rail, fill, thumb, fraction) in &self.slider_marks {
            if let (Some(&r), Some(&f), Some(&t)) =
                (index_of.get(&rail), index_of.get(&fill), index_of.get(&thumb))
            {
                slider_marks.push((r, f, t, fraction));
            }
        }

        let mut inline_edit_marks = Vec::new();
        for &(view, caret_x) in &self.inline_edit_marks {
            if let Some(&v) = index_of.get(&view) {
                inline_edit_marks.push((v, caret_x));
            }
        }

        Some(UiSubtreeSnapshot {
            nodes,
            layout_styles,
            relative_edges,
            paint_bands,
            slider_marks,
            inline_edit_marks,
        })
    }

    /// Replay a [`UiSubtreeSnapshot`] into `self`, returning the new root node handle.
    pub fn splice_subtree(&mut self, snapshot: &UiSubtreeSnapshot) -> Option<UiNodeId> {
        if snapshot.nodes.is_empty() {
            return None;
        }
        let count = snapshot.nodes.len();
        thread_local! {
            static REMAP_BUF: std::cell::RefCell<Vec<UiNodeId>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        REMAP_BUF.with_borrow_mut(|remapped| {
            remapped.clear();
            remapped.resize(count, UiNodeId::from_raw_u64(0));
            let band_offset = self.paint_bands.len();
            if !snapshot.paint_bands.is_empty() {
                self.paint_bands.extend_from_slice(&snapshot.paint_bands);
            }
            self.slider_marks.reserve(snapshot.slider_marks.len());
            self.inline_edit_marks
                .reserve(snapshot.inline_edit_marks.len());
            // Mark name_index dirty lazily rather than cloning & hashing every spliced name eagerly.
            self.name_index_dirty.set(true);

            match &mut self.layout {
                LayoutEngine::Immediate(taffy) => {
                    let mut solver_ids = vec![taffy::NodeId::new(0); count];
                    let mut child_solvers = Vec::new();
                    for idx in (0..count).rev() {
                        let sn = &snapshot.nodes[idx];
                        let layout_style = snapshot.layout_styles[idx].taffy();
                        let solver_id = if sn.children.is_empty() {
                            taffy.new_leaf(layout_style).expect("taffy new_leaf")
                        } else {
                            child_solvers.clear();
                            child_solvers.extend(sn.children.iter().map(|&c| solver_ids[c]));
                            taffy
                                .new_with_children(layout_style, &child_solvers)
                                .expect("taffy new_with_children")
                        };
                        solver_ids[idx] = solver_id;
                    }
                    // Insert nodes in preorder so `find_by_name` keeps the first duplicate identically to cold `UiTree::spawn`.
                    for idx in 0..count {
                        let sn = &snapshot.nodes[idx];
                        let parent = sn.parent.map(|p| remapped[p]);
                        let bands = if sn.paint_bands.is_empty() {
                            0..0
                        } else {
                            (band_offset + sn.paint_bands.start)..(band_offset + sn.paint_bands.end)
                        };
                        let id = self.nodes.insert(super::UiNode {
                            name: sn.name.clone(),
                            accessible_label: sn.accessible_label.clone(),
                            tooltip: sn.tooltip.clone(),
                            kind: sn.kind.clone(),
                            style: sn.style,
                            parent,
                            children: Vec::with_capacity(sn.children.len()),
                            computed_rect: super::UiRect::default(),
                            paint_bands: bands,
                            solver: super::SolverNode::Immediate(solver_ids[idx]),
                            pending_style_check: false,
                            layout_dirty: true,
                        });
                        remapped[idx] = id;
                        if let Some(p_id) = parent
                            && let Some(p_node) = self.nodes.get_mut(p_id)
                        {
                            p_node.children.push(id);
                        }
                    }
                }
                LayoutEngine::Recorded(inputs) => {
                    let base_slot =
                        inputs.splice_precomputed(&snapshot.layout_styles, &snapshot.relative_edges);
                    // Insert nodes in preorder so `find_by_name` keeps the first duplicate identically to cold `UiTree::spawn`.
                    for idx in 0..count {
                        let sn = &snapshot.nodes[idx];
                        let parent = sn.parent.map(|p| remapped[p]);
                        let bands = if sn.paint_bands.is_empty() {
                            0..0
                        } else {
                            (band_offset + sn.paint_bands.start)..(band_offset + sn.paint_bands.end)
                        };
                        let id = self.nodes.insert(super::UiNode {
                            name: sn.name.clone(),
                            accessible_label: sn.accessible_label.clone(),
                            tooltip: sn.tooltip.clone(),
                            kind: sn.kind.clone(),
                            style: sn.style,
                            parent,
                            children: Vec::with_capacity(sn.children.len()),
                            computed_rect: super::UiRect::default(),
                            paint_bands: bands,
                            solver: super::SolverNode::Recorded(base_slot + idx),
                            pending_style_check: false,
                            layout_dirty: true,
                        });
                        remapped[idx] = id;
                        if let Some(p_id) = parent
                            && let Some(p_node) = self.nodes.get_mut(p_id)
                        {
                            p_node.children.push(id);
                        }
                    }
                }
            }

            for &(rail, fill, thumb, fraction) in &snapshot.slider_marks {
                if let (Some(&r), Some(&f), Some(&t)) =
                    (remapped.get(rail), remapped.get(fill), remapped.get(thumb))
                {
                    self.slider_marks.push((r, f, t, fraction));
                }
            }
            for &(view, caret_x) in &snapshot.inline_edit_marks {
                if let Some(&v) = remapped.get(view) {
                    self.inline_edit_marks.push((v, caret_x));
                }
            }

            Some(remapped[0])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{FlexDir, UiRect};

    fn assert_rect_eq(a: UiRect, b: UiRect) {
        assert!((a.x - b.x).abs() < 1e-4, "x mismatch: {a:?} vs {b:?}");
        assert!((a.y - b.y).abs() < 1e-4, "y mismatch: {a:?} vs {b:?}");
        assert!((a.width - b.width).abs() < 1e-4, "w mismatch: {a:?} vs {b:?}");
        assert!((a.height - b.height).abs() < 1e-4, "h mismatch: {a:?} vs {b:?}");
    }

    #[test]
    fn snapshot_and_splice_preserve_topology_names_metadata_marks_and_layout() {
        for (mut src, mut dst) in [
            (UiTree::new(), UiTree::new()),
            (
                UiTree::with_engine(LayoutEngine::Recorded(super::super::layout_cache::Inputs::default())),
                UiTree::with_engine(LayoutEngine::Recorded(super::super::layout_cache::Inputs::default())),
            ),
        ] {
            let root = src.spawn(
                "inspector_root",
                WidgetKind::Panel,
                UiStyle {
                    direction: FlexDir::Column,
                    width: Some(300.0),
                    height: Some(200.0),
                    padding: 8.0,
                    gap: 6.0,
                    ..Default::default()
                },
            );
            src.set_root(root);
            src.get_mut(root).unwrap().accessible_label = Some("Inspector Root".into());
            src.set_tooltip(root, "Root tooltip");

            let label = src.spawn(
                "title",
                WidgetKind::Label { text: "Transform".into(), font_size: 13.0 },
                UiStyle { height: Some(24.0), ..Default::default() },
            );
            src.set_tooltip(label, "Component title");
            src.add_child(root, label);

            let rail = src.spawn(
                "slider_rail",
                WidgetKind::Panel,
                UiStyle { height: Some(18.0), ..Default::default() },
            );
            let mark_style = UiStyle {
                absolute_pos: Some([0.0, 0.0]),
                hit_test_transparent: true,
                ..Default::default()
            };
            let fill = src.spawn("slider_fill", WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(4.0), ..mark_style });
            let thumb = src.spawn("slider_thumb", WidgetKind::Panel, UiStyle { width: Some(10.0), height: Some(10.0), ..mark_style });
            src.add_child(root, rail);
            src.add_slider_marks(rail, fill, thumb, 0.4);

            let edit_view = src.spawn(
                "edit_view",
                WidgetKind::Panel,
                UiStyle { height: Some(20.0), clip_children: true, ..Default::default() },
            );
            let edit_text = src.spawn(
                "edit_text",
                WidgetKind::Label { text: "1.25".into(), font_size: 12.0 },
                UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(80.0), height: Some(16.0), ..Default::default() },
            );
            src.add_child(root, edit_view);
            src.add_child(edit_view, edit_text);
            src.follow_inline_edit_caret(edit_view, 28.0);

            src.compute_layout(300.0, 200.0);

            let snap = src.snapshot_subtree(root).expect("snapshot");
            assert_eq!(snap.node_count(), 7);
            assert_eq!(snap.slider_marks.len(), 1);
            assert_eq!(snap.inline_edit_marks.len(), 1);

            let spliced_root = dst.splice_subtree(&snap).expect("splice");
            dst.set_root(spliced_root);
            dst.compute_layout(300.0, 200.0);

            assert_eq!(dst.len(), src.len());
            assert_eq!(dst.slider_marks.len(), 1);
            assert_eq!(dst.inline_edit_marks.len(), 1);
            assert_eq!(dst.tooltip(spliced_root), Some("Root tooltip"));
            assert_eq!(dst.get(spliced_root).unwrap().accessible_label.as_deref(), Some("Inspector Root"));

            for name in ["inspector_root", "title", "slider_rail", "slider_fill", "slider_thumb", "edit_view", "edit_text"] {
                let src_id = src.find_by_name(name).expect("src lookup");
                let dst_id = dst.find_by_name(name).expect("dst lookup");
                assert_eq!(dst.tooltip(dst_id), src.tooltip(src_id));
                assert_eq!(dst.get(dst_id).unwrap().accessible_label, src.get(src_id).unwrap().accessible_label);
                assert_eq!(dst.get(dst_id).unwrap().kind, src.get(src_id).unwrap().kind);
                assert_eq!(dst.get(dst_id).unwrap().children.len(), src.get(src_id).unwrap().children.len());
                assert_rect_eq(dst.get(dst_id).unwrap().computed_rect, src.get(src_id).unwrap().computed_rect);
            }
        }
    }

    #[test]
    fn visual_style_and_tooltip_fast_paths_do_not_dirty_name_index_or_layout_checks() {
        let mut tree = UiTree::new();
        let node = tree.spawn("swatch", WidgetKind::Panel, UiStyle {
            width: Some(40.0),
            height: Some(20.0),
            fill_color: [0.1, 0.2, 0.3, 1.0],
            ..Default::default()
        });
        tree.set_root(node);
        tree.compute_layout(100.0, 100.0);
        assert!(!tree.name_index_dirty.get());
        assert!(tree.pending_style_checks.is_empty());
        let updates_before = tree.solver_style_updates;

        tree.set_tooltip(node, "Color swatch");
        assert_eq!(tree.tooltip(node), Some("Color swatch"));
        assert!(!tree.name_index_dirty.get());
        assert!(tree.pending_style_checks.is_empty());

        tree.set_visual_style(
            node,
            Some([0.9, 0.2, 0.1, 1.0]),
            Some([1.0, 1.0, 1.0, 1.0]),
            Some(8.0),
            Some([0.0, 0.0, 0.0, 1.0]),
        );
        let st = tree.get(node).unwrap().style;
        assert_eq!(st.fill_color, [0.9, 0.2, 0.1, 1.0]);
        assert_eq!(st.border_color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(st.corner_radius, 8.0);
        assert_eq!(st.text_color, [0.0, 0.0, 0.0, 1.0]);
        assert!(!tree.name_index_dirty.get());
        assert!(tree.pending_style_checks.is_empty());
        assert_eq!(tree.solver_style_updates, updates_before);

        // Layout-neutral replacement via set_node_visual_style skips dirtying & solver updates.
        let mut paint_only = st;
        paint_only.shadow_blur = 4.0;
        paint_only.fill_color = [0.2, 0.3, 0.4, 1.0];
        tree.set_node_visual_style(node, paint_only);
        assert_eq!(tree.get(node).unwrap().style.shadow_blur, 4.0);
        assert!(!tree.name_index_dirty.get());
        assert!(tree.pending_style_checks.is_empty());
        assert_eq!(tree.solver_style_updates, updates_before);

        // Layout-changing replacement updates the solver while keeping name_index clean.
        let mut resized = paint_only;
        resized.width = Some(64.0);
        tree.set_node_visual_style(node, resized);
        assert!(!tree.name_index_dirty.get());
        assert!(tree.pending_style_checks.is_empty());
        assert_eq!(tree.solver_style_updates, updates_before + 1);
    }

    #[test]
    fn splice_subtree_keeps_first_duplicate_name_in_both_engines() {
        for (mut src, mut dst) in [
            (UiTree::new(), UiTree::new()),
            (
                UiTree::with_engine(LayoutEngine::Recorded(super::super::layout_cache::Inputs::default())),
                UiTree::with_engine(LayoutEngine::Recorded(super::super::layout_cache::Inputs::default())),
            ),
        ] {
            let root = src.spawn("root", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column,
                width: Some(120.0),
                ..Default::default()
            });
            let first = src.spawn("dup", WidgetKind::Label { text: "first".into(), font_size: 11.0 }, UiStyle { height: Some(18.0), ..Default::default() });
            let second = src.spawn("dup", WidgetKind::Label { text: "second".into(), font_size: 11.0 }, UiStyle { height: Some(18.0), ..Default::default() });
            src.add_child(root, first);
            src.add_child(root, second);
            src.set_root(root);

            let src_first = src.find_by_name("dup").unwrap();
            assert_eq!(src_first, first);

            let snap = src.snapshot_subtree(root).unwrap();
            let spliced = dst.splice_subtree(&snap).unwrap();
            dst.set_root(spliced);
            let dst_first = dst.find_by_name("dup").unwrap();
            assert!(matches!(&dst.get(dst_first).unwrap().kind, WidgetKind::Label { text, .. } if text == "first"));
            assert_eq!(dst.get(spliced).unwrap().children[0], dst_first);
        }
    }
}
