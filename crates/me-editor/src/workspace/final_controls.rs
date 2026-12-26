//! Candidates in the final, laid-out publication, including controls in floating windows and popups.
//! Keep the original UiTree iteration order for duplicate names and tied visual rows.
use me_ui::{UiNode, UiNodeId, UiRect, UiTree};

#[derive(Default)]
pub(crate) struct Nodes(Vec<UiNodeId>);

impl Nodes {
    pub(crate) fn iter<'a>(
        &'a self,
        tree: &'a UiTree,
    ) -> impl Iterator<Item = (UiNodeId, &'a UiNode)> + 'a {
        self.0
            .iter()
            .copied()
            .filter_map(move |id| Some((id, tree.get(id)?)))
    }

    pub(crate) fn rect(&self, tree: &UiTree, name: &str) -> Option<UiRect> {
        self.iter(tree)
            .find(|(_, node)| node.name == name)
            .map(|(_, node)| node.computed_rect)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Default)]
pub(crate) struct FinalControls {
    pub(crate) root: Option<UiRect>,
    pub(crate) inspector: Option<UiRect>,
    pub(crate) particle_2d: Nodes,
    pub(crate) particle_3d: Nodes,
    pub(crate) navigation: Nodes,
}

impl FinalControls {
    #[cfg(test)]
    pub(crate) fn collect(tree: &UiTree) -> Self {
        Self::collect_nodes(tree.iter())
    }

    pub(crate) fn collect_and_finalize_strokes(tree: &mut UiTree) -> Self {
        let mut strokes = Vec::new();
        // Snapshot stroke parent rects before writing any updates, including nested strokes.
        let controls = Self::collect_nodes(tree.iter().inspect(|&(id, node)| {
            if let Some(rect) = crate::rect_tool_layout::stroke_rect(tree, node) { strokes.push((id, rect)); }
        }));
        crate::rect_tool_layout::apply_stroke_rects(tree, strokes);
        controls
    }

    fn collect_nodes<'a>(nodes: impl Iterator<Item = (UiNodeId, &'a UiNode)>) -> Self {
        let mut controls = Self::default();
        for (id, node) in nodes {
            let name = node.name.as_str();
            match name {
                "EditorRoot" => {
                    controls.root.get_or_insert(node.computed_rect);
                }
                "InspectorBody" => {
                    controls.inspector.get_or_insert(node.computed_rect);
                }
                name if name.starts_with("Particle2D") && !name.contains("::") => {
                    controls.particle_2d.0.push(id)
                }
                name if name.starts_with("Particle3D") && !name.contains("::") => {
                    controls.particle_3d.0.push(id)
                }
                crate::nav_actions::link::FOLD | crate::nav_actions::link::MENU => {
                    controls.navigation.0.push(id)
                }
                name if name.starts_with("Nav") => controls.navigation.0.push(id),
                _ => {}
            }
        }
        controls
    }
}

#[cfg(test)]
mod tests;
