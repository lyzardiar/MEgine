//! IDE-grade `DockWorkspace`: supports single-window recursive splits/tabs (M2)
//! AND detachable multi-window floating dock surfaces (M2.5) with RON layout persistence.

use crate::tree::UiRect;
use me_platform::WindowId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DockTab {
    pub id: String,
    pub title: String,
    pub closable: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DockNode {
    Tabs {
        tabs: Vec<DockTab>,
        active: usize,
    },
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<DockNode>,
        second: Box<DockNode>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FloatingDockWindow {
    pub window_id: u64,
    pub title: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub root: DockNode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DockWorkspace {
    pub main: DockNode,
    pub floating: Vec<FloatingDockWindow>,
    next_floating_id: u64,
}

impl DockWorkspace {
    /// Standard MEngine v2 IDE default layout (Hierarchy | Scene/Game Viewport | Inspector + Bottom Assets/Console/Profiler).
    pub fn default_editor_layout() -> Self {
        let left = DockNode::Tabs {
            tabs: vec![DockTab {
                id: "hierarchy".into(),
                title: "Hierarchy".into(),
                closable: false,
            }],
            active: 0,
        };
        let center_top = DockNode::Tabs {
            tabs: vec![
                DockTab {
                    id: "scene_view".into(),
                    title: "Scene".into(),
                    closable: false,
                },
                DockTab {
                    id: "game_view".into(),
                    title: "Game".into(),
                    closable: false,
                },
            ],
            active: 0,
        };
        let center_bottom = DockNode::Tabs {
            tabs: vec![
                DockTab {
                    id: "assets".into(),
                    title: "Assets".into(),
                    closable: false,
                },
                DockTab {
                    id: "console".into(),
                    title: "Console".into(),
                    closable: false,
                },
                DockTab {
                    id: "profiler".into(),
                    title: "Profiler".into(),
                    closable: true,
                },
            ],
            active: 0,
        };
        let center = DockNode::Split {
            axis: SplitAxis::Vertical,
            ratio: 0.72,
            first: Box::new(center_top),
            second: Box::new(center_bottom),
        };
        let right = DockNode::Tabs {
            tabs: vec![
                DockTab {
                    id: "inspector".into(),
                    title: "Inspector".into(),
                    closable: false,
                },
                DockTab {
                    id: "copilot".into(),
                    title: "AI Copilot".into(),
                    closable: true,
                },
                DockTab {
                    id: "material_preview".into(),
                    title: "Material".into(),
                    closable: true,
                },
            ],
            active: 0,
        };
        let left_center = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.2,
            first: Box::new(left),
            second: Box::new(center),
        };
        Self {
            main: DockNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.78,
                first: Box::new(left_center),
                second: Box::new(right),
            },
            floating: Vec::new(),
            next_floating_id: 2,
        }
    }

    /// Resolve every active dock panel ID to its pixel rectangle inside `bounds`.
    pub fn resolve_rects(&self, bounds: UiRect) -> Vec<(String, UiRect)> {
        let mut out = Vec::new();
        resolve_node(&self.main, bounds, &mut out);
        out
    }

    /// Detach a tab into an independent multi-window floating dock surface (M2.5).
    pub fn detach_to_floating(&mut self, tab: DockTab, pos: [f32; 2], size: [f32; 2]) -> WindowId {
        let wid = self.next_floating_id;
        self.next_floating_id += 1;
        self.floating.push(FloatingDockWindow {
            window_id: wid,
            title: tab.title.clone(),
            position: pos,
            size,
            root: DockNode::Tabs {
                tabs: vec![tab],
                active: 0,
            },
        });
        WindowId(wid)
    }
}

fn resolve_node(node: &DockNode, rect: UiRect, out: &mut Vec<(String, UiRect)>) {
    match node {
        DockNode::Tabs { tabs, active } => {
            if let Some(tab) = tabs.get(*active).or_else(|| tabs.first()) {
                out.push((tab.id.clone(), rect));
            }
        }
        DockNode::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let r = ratio.clamp(0.08, 0.92);
            let gap = 4.0;
            let (a, b) = match axis {
                SplitAxis::Horizontal => {
                    let w1 = ((rect.width - gap) * r).max(16.0);
                    let w2 = (rect.width - gap - w1).max(16.0);
                    (
                        UiRect { x: rect.x, y: rect.y, width: w1, height: rect.height },
                        UiRect { x: rect.x + w1 + gap, y: rect.y, width: w2, height: rect.height },
                    )
                }
                SplitAxis::Vertical => {
                    let h1 = ((rect.height - gap) * r).max(16.0);
                    let h2 = (rect.height - gap - h1).max(16.0);
                    (
                        UiRect { x: rect.x, y: rect.y, width: rect.width, height: h1 },
                        UiRect { x: rect.x, y: rect.y + h1 + gap, width: rect.width, height: h2 },
                    )
                }
            };
            resolve_node(first, a, out);
            resolve_node(second, b, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_dock_resolves_all_core_panels_and_floating_detach() {
        let mut ws = DockWorkspace::default_editor_layout();
        let rects = ws.resolve_rects(UiRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 });
        assert_eq!(rects.len(), 4); // hierarchy, scene_view, assets, inspector
        let wid = ws.detach_to_floating(
            DockTab { id: "profiler".into(), title: "Profiler".into(), closable: true },
            [200.0, 120.0],
            [640.0, 400.0],
        );
        assert_eq!(wid, WindowId(2));
        assert_eq!(ws.floating.len(), 1);
    }
}
