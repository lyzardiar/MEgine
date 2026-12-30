//! Built-in workspace presets and docking tests.

use crate::dock::{DockNode, DockTab, DockWorkspace, SplitAxis};

impl DockWorkspace {
    /// Unity `Default` layout: Left `Hierarchy` | Center (`Scene/Game` + Bottom `Project/Console/Profiler/Timeline`) | Right `Inspector/Lighting/Chat`.
    pub fn default_editor_layout() -> Self {
        let left = DockNode::Tabs {
            tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)],
            active: 0,
        };
        let center_top = DockNode::Tabs {
            tabs: vec![
                DockTab::new("scene_view", "Scene", false),
                DockTab::new("game_view", "Game", true),
            ],
            active: 0,
        };
        let center_bottom = DockNode::Tabs {
            tabs: vec![
                DockTab::new("project", "Project", true),
                DockTab::new("console", "Console", true),
                DockTab::new("profiler", "Profiler", true),
                DockTab::new("timeline", "Timeline", true),
            ],
            active: 0,
        };
        let center = DockNode::Split {
            axis: SplitAxis::Vertical,
            ratio: 0.68,
            first: Box::new(center_top),
            second: Box::new(center_bottom),
        };
        let right = DockNode::Tabs {
            tabs: vec![
                DockTab::new("inspector", "Inspector", true),
                DockTab::new("lighting", "Lighting", true),
                DockTab::new("copilot", "AI Chat", true),
            ],
            active: 0,
        };
        let left_center = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.23,
            first: Box::new(left),
            second: Box::new(center),
        };
        Self {
            main: DockNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.77,
                first: Box::new(left_center),
                second: Box::new(right),
            },
            floating: Vec::new(),
            maximized: None,
            next_floating_id: 2,
        }
    }

    /// Authentic Unity `2 by 3` layout: Left (`Scene` top + `Game` bottom simultaneous!) | `Hierarchy` | `Project/Console` | `Inspector/Lighting`.
    pub fn unity_two_by_three_layout() -> Self {
        let viewports = DockNode::Split {
            axis: SplitAxis::Vertical,
            ratio: 0.52,
            first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false)], active: 0 }),
            second: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("game_view", "Game", true)], active: 0 }),
        };
        let hier = DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 };
        let proj = DockNode::Tabs {
            tabs: vec![DockTab::new("project", "Project", true), DockTab::new("console", "Console", true)],
            active: 0,
        };
        let insp = DockNode::Tabs {
            tabs: vec![DockTab::new("inspector", "Inspector", true), DockTab::new("lighting", "Lighting", true)],
            active: 0,
        };
        let mid = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.45,
            first: Box::new(hier),
            second: Box::new(proj),
        };
        let left_three = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.56,
            first: Box::new(viewports),
            second: Box::new(mid),
        };
        Self {
            main: DockNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.78,
                first: Box::new(left_three),
                second: Box::new(insp),
            },
            floating: Vec::new(),
            maximized: None,
            next_floating_id: 2,
        }
    }

    /// Unity `Tall` layout: Full-height `Scene/Game` | (`Hierarchy` over `Project/Console`) | `Inspector`.
    pub fn unity_tall_layout() -> Self {
        let vp = DockNode::Tabs {
            tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("game_view", "Game", true)],
            active: 0,
        };
        let mid = DockNode::Split {
            axis: SplitAxis::Vertical,
            ratio: 0.50,
            first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 }),
            second: Box::new(DockNode::Tabs {
                tabs: vec![DockTab::new("project", "Project", true), DockTab::new("console", "Console", true)],
                active: 0,
            }),
        };
        let right = DockNode::Tabs {
            tabs: vec![
                DockTab::new("inspector", "Inspector", true),
                DockTab::new("lighting", "Lighting", true),
                DockTab::new("copilot", "AI Chat", true),
            ],
            active: 0,
        };
        let left_mid = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.65,
            first: Box::new(vp),
            second: Box::new(mid),
        };
        Self {
            main: DockNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.76,
                first: Box::new(left_mid),
                second: Box::new(right),
            },
            floating: Vec::new(),
            maximized: None,
            next_floating_id: 2,
        }
    }

    /// The Code panel already owns the project explorer. Keep Chat in a separate full-height pane.
    pub fn code_chat_layout() -> Self {
        let code = DockNode::Tabs {
            tabs: vec![
                DockTab::new("code_editor", "Code", true),
                DockTab::new("scene_view", "Scene", false),
                DockTab::new("game_view", "Game", true),
            ],
            active: 0,
        };
        let chat = DockNode::Tabs {
            tabs: vec![DockTab::new("copilot", "AI Chat", true), DockTab::new("inspector", "Inspector", true)],
            active: 0,
        };
        Self {
            main: DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.74, first: Box::new(code), second: Box::new(chat) },
            floating: Vec::new(),
            maximized: None,
            next_floating_id: 2,
        }
    }

    /// Unity `Wide` layout: Top (`Hierarchy` | `Scene/Game` | `Inspector`) + Full-width bottom (`Project/Console/Profiler/Timeline`).
    pub fn unity_wide_layout() -> Self {
        let top_left_center = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.24,
            first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("hierarchy", "Hierarchy", true)], active: 0 }),
            second: Box::new(DockNode::Tabs {
                tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("game_view", "Game", true)],
                active: 0,
            }),
        };
        let top = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.76,
            first: Box::new(top_left_center),
            second: Box::new(DockNode::Tabs {
                tabs: vec![
                    DockTab::new("inspector", "Inspector", true),
                    DockTab::new("lighting", "Lighting", true),
                    DockTab::new("copilot", "AI Chat", true),
                ],
                active: 0,
            }),
        };
        let bottom = DockNode::Tabs {
            tabs: vec![
                DockTab::new("project", "Project", true),
                DockTab::new("console", "Console", true),
                DockTab::new("profiler", "Profiler", true),
                DockTab::new("timeline", "Timeline", true),
            ],
            active: 0,
        };
        Self {
            main: DockNode::Split {
                axis: SplitAxis::Vertical,
                ratio: 0.68,
                first: Box::new(top),
                second: Box::new(bottom),
            },
            floating: Vec::new(),
            maximized: None,
            next_floating_id: 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::DockDropZone;
    use crate::tree::UiRect;
    use me_platform::WindowId;

    #[test]
    fn default_dock_resolves_all_core_panels_and_floating_detach_redock() {
        let mut ws = DockWorkspace::default_editor_layout();
        let rects = ws.resolve_rects(UiRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 });
        assert_eq!(rects.len(), 4);
        assert!(ws.float_existing_tab("r011", 2, [200.0, 120.0], [640.0, 400.0]).is_some());
        assert_eq!(ws.floating.len(), 1);
        let wid = ws.floating[0].window_id;
        assert!(ws.dock_drop(&format!("f{wid}_r"), 0, "r011", DockDropZone::Center));
        assert!(ws.floating.is_empty());
        assert!(ws.is_tab_present("profiler"));

        let wid2 = ws.detach_to_floating(DockTab::new("timeline", "Timeline", true), [80.0, 80.0], [500.0, 320.0]);
        assert_eq!(wid2, WindowId(3));
    }

    #[test]
    fn two_by_three_shows_scene_and_game_simultaneously_and_supports_split_and_maximize() {
        let mut ws = DockWorkspace::unity_two_by_three_layout();
        let rects = ws.resolve_rects(UiRect { x: 0.0, y: 0.0, width: 1600.0, height: 900.0 });
        assert!(rects.iter().any(|(id, _)| id == "scene_view"));
        assert!(rects.iter().any(|(id, _)| id == "game_view"));

        assert!(ws.dock_drop("r011", 1, "r010", DockDropZone::Bottom));
        let rects2 = ws.resolve_rects(UiRect { x: 0.0, y: 0.0, width: 1600.0, height: 900.0 });
        assert!(rects2.iter().any(|(id, _)| id == "console"));
        assert!(rects2.iter().any(|(id, _)| id == "project"));
        assert!(rects2.iter().any(|(id, _)| id == "hierarchy"));

        ws.toggle_maximize(DockTab::new("scene_view", "Scene", false));
        assert_eq!(ws.maximized.as_ref().map(|t| t.id.as_str()), Some("scene_view"));
        ws.toggle_maximize(DockTab::new("scene_view", "Scene", false));
        assert!(ws.maximized.is_none());
    }
}
