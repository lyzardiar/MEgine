//! Compose the Player window tree for both native publication and headless evidence.

use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use me_ui_bridge::CanvasA11ySnapshot;

const WINDOW_ROOT: NodeId = NodeId(0);

pub(crate) fn window_tree(snapshot: Option<&CanvasA11ySnapshot>) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("MEngine v2 Player");
    let mut tree = TreeUpdate { nodes: vec![(WINDOW_ROOT, root)], tree: Some(TreeInfo::new(WINDOW_ROOT)), tree_id: TreeId::ROOT, focus: WINDOW_ROOT };
    if let Some(snapshot) = snapshot { snapshot.attach_to(&mut tree, WINDOW_ROOT); }
    tree
}
