use super::{EDGE, MUTED, Ui};
use me_ui::{UiNodeId, UiRect, UiStyle};
use std::collections::HashMap;

const GAP: f32 = 2.0;
const END_INSET: f32 = 4.0;
const BAR_WIDTH: f32 = 3.0;
const SCROLL: &str = "HubProjectDetailsScroll";

pub(crate) struct DetailScroll {
    pub offset: usize,
    pub max_offset: usize,
    focus_offsets: HashMap<String, (usize, usize)>,
}

impl DetailScroll {
    pub fn reveal(&self, id: &str, offset: usize) -> Option<usize> {
        let &(first, last) = self.focus_offsets.get(id)?;
        Some(offset.clamp(first, last))
    }
}

pub(super) fn content(ui: &mut Ui<'_>, pane: UiNodeId, width: f32) -> UiNodeId {
    let viewport = ui.panel(pane, SCROLL, UiStyle { clip_children: true, flex_grow: 1.0, ..Default::default() });
    let inner = ui.panel(viewport, "HubProjectDetailsScroll::content", UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(width - BAR_WIDTH - GAP), gap: GAP, ..Default::default()
    });
    ui.detail_content = Some((viewport, inner));
    inner
}

pub(super) fn finish(ui: &mut Ui<'_>, size: [u32; 2]) -> Option<DetailScroll> {
    let (viewport, inner) = ui.detail_content?;
    let rect = ui.tree.get(viewport)?.computed_rect;
    let inner_node = ui.tree.get(inner)?;
    let blocks = &inner_node.children;
    let mut starts = blocks.iter().filter_map(|id| ui.tree.get(*id).map(|node| node.computed_rect.y)).collect::<Vec<_>>();
    let end = bottom(ui.tree.get(*blocks.last()?)?.computed_rect);
    if starts.is_empty() { return None; }
    let visible = (rect.height - END_INSET * ui.scale).max(0.0);
    let actions = ui.actions.iter().filter_map(|(name, id)| {
        let target = ui.tree.get(*id)?;
        let mut child = target;
        while let Some(parent) = child.parent {
            if parent == inner { return Some((name, target.computed_rect, child.computed_rect.y)); }
            child = ui.tree.get(parent)?;
        }
        None
    }).collect::<Vec<_>>();
    for (_, target, block_top) in &actions {
        let last_start = (bottom(*target) - visible).ceil();
        // A tall diagnostic can need a stop inside its card to expose its recovery action.
        if last_start > *block_top && last_start <= target.y { starts.push(last_start); }
    }
    starts.sort_by(f32::total_cmp);
    starts.dedup();
    let max_offset = starts.partition_point(|y| end - y > visible).min(starts.len() - 1);
    let focus_offsets = actions.into_iter().filter_map(|(name, target, _)| {
        let first = starts.partition_point(|y| bottom(target) - y > visible);
        let last = starts.partition_point(|y| *y <= target.y).saturating_sub(1).min(max_offset);
        (first <= last).then(|| (name.clone(), (first, last)))
    }).collect();
    let offset = ui.state.detail_offset.min(max_offset);
    let shift = starts[offset] - rect.y;
    let mut style = inner_node.style;
    style.absolute_pos = Some([0.0, -shift]);
    ui.tree.set_style(inner, style);
    if max_offset > 0 {
        let height = rect.height / ui.scale;
        let content_height = (end - rect.y) / ui.scale + END_INSET;
        let thumb_height = (height * height / content_height).clamp(0.0, height).max(16.0_f32.min(height));
        let thumb_top = (height - thumb_height) * shift / (starts[max_offset] - rect.y);
        for (id, top, bar_height, fill_color) in [("HubProjectDetailsScroll::bar", 0.0, height, EDGE), ("HubProjectDetailsScroll::thumb", thumb_top, thumb_height, MUTED)] {
            ui.panel(viewport, id, UiStyle { width: Some(BAR_WIDTH), height: Some(bar_height), absolute_pos: Some([rect.width / ui.scale - BAR_WIDTH, top]), fill_color, corner_radius: 0.0, ..Default::default() });
        }
    }
    if shift != 0.0 || max_offset > 0 { ui.tree.compute_layout(size[0] as f32, size[1] as f32); }
    Some(DetailScroll { offset, max_offset, focus_offsets })
}

fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }

#[cfg(test)]
mod input_tests {
    use crate::{catalog::{Entry, Store}, input, install::Install, shell::{self, Layout}, state::{Modal, Page, ProjectRow, Prompt, State, Verified}};
    use me_project::{EngineManifest, PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectTemplate, Role, SCHEMA_VERSION, unique_id};
    use me_ui::{UiNode, WidgetKind};
    use std::{fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};
    use winit::keyboard::{Key, ModifiersState, NamedKey};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("hub-input-{}", unique_id().unwrap()));
            fs::create_dir_all(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }

        fn state(&self) -> State {
            let mut state = State::new(Store::new(self.0.join("state")), true);
            let path = self.0.join("示例 工程");
            fs::create_dir_all(&path).unwrap();
            let manifest = ProjectManifest {
                schema_version: SCHEMA_VERSION, name: "示例 工程".into(), engine_version: "2.0.0".into(), engine_build: None,
                template: Some(ProjectTemplate::Canvas2D), startup_scene: "Main.mscene.ron".into(), script_entry: "Missing.mscript".into(), scenes: None,
            };
            me_project::atomic_ron(&path.join(PROJECT_FILE), &manifest, true).unwrap();
            fs::write(path.join("Main.mscene.ron"), "fixture").unwrap();
            let project = Project::open(&path).unwrap();
            let entry = Entry::from_project(&project);
            let missing = Entry { root: self.0.join("Moved"), name: "Moved".into(), ..entry.clone() };
            state.snapshot.catalog.entries = vec![entry.clone(), missing.clone()];
            state.snapshot.recent = vec![
                ProjectRow::new(entry.clone(), Ok(project)),
                ProjectRow::new(missing, Err(ProjectError::new("ProjectMissing", "moved"))),
            ];
            state.projects_loading = false;
            state.select(entry.root);
            state
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
    }

    fn install(state: &mut State, build: &str, version: &str) {
        let root = state.store.dir.join(build);
        let manifest = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: version.into(), build_id: build.into(),
            host_os: std::env::consts::OS.into(), host_arch: std::env::consts::ARCH.into(), editor: "editor".into(), cli: "cli".into(), player: Some("player".into()) };
        state.snapshot.catalog.engines.push(root.clone());
        state.snapshot.installs.push(Verified { root: root.clone(), install: Ok(Install { root, manifest }), roles: vec![Ok("editor".into()), Ok("cli".into()), Ok("player".into())] });
    }

    fn node<'a>(layout: &'a Layout, id: &str) -> Option<&'a UiNode> {
        layout.tree.iter().find_map(|(_, node)| (node.name == id).then_some(node))
    }

    fn hit(layout: &Layout, id: &str) -> bool {
        let rect = node(layout, id).unwrap().computed_rect;
        layout.hit(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0).as_deref() == Some(id)
    }

    #[test]
    fn narrow_drawer_scrolls_to_every_action() {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        install(&mut state, "first", "2.0.0");
        install(&mut state, "second", "2.0.0");
        state.engine_menu = true;
        let root = state.selected.clone().unwrap();
        let failure = crate::launch_runner::Failure {
            error: ProjectError::at("SceneLoadFailed", &root.join("Main.mscene.ron"), "1:1: expected scene magic or RON header"),
            attempt_dir: Some(fixture.0.join("attempt")),
            lock_conflict: None,
        };
        state.diagnostics.insert(root.clone(), failure.clone());
        for (size, dpi, expected_height) in [([680, 560], 1.0, 235.2), ([640, 480], 1.0, 210.0), ([960, 720], 1.5, 210.0)] {
            state.detail_offset = 0;
            let build = |state: &State| shell::build(state, size, dpi, None);
            let first = build(&state);
            let detail = node(&first, "HubProjectDetails").unwrap().computed_rect;
            assert!((detail.height - expected_height * dpi).abs() <= 1.0);
            assert!(hit(&first, "ProjRow_0") && hit(&first, "ProjRow_1"));
            assert!(hit(&first, "HubRetryLaunch"));
            assert!(!hit(&first, "HubRemoveRecordBtn"));
            assert!(first.detail_contains(detail.x + 20.0, detail.y + detail.height - 2.0));
            assert!(!first.detail_contains(detail.x + 20.0, detail.y - 2.0));
            for id in ["HubProjectDetailsScroll::bar", "HubProjectDetailsScroll::thumb"] {
                let bar = node(&first, id).unwrap();
                assert_eq!(bar.style.width, Some(3.0 * dpi));
                assert_eq!(bar.style.corner_radius, 0.0);
            }
            let max = first.detail_scroll.as_ref().unwrap().max_offset;
            assert!(max > 4);
            let ids = ["HubProjEnginePickBtn", "HubProjectEngine_0", "HubProjectEngine_1", "HubSceneOverridePickBtn", "HubCacheRescanBtn", "HubRevealBtn", "HubRemoveRecordBtn"];
            let mut seen = std::collections::HashSet::new();
            for _ in 0..=max {
                let layout = build(&state);
                for id in ids { if hit(&layout, id) { seen.insert(id); } }
                input::scroll(&mut state, &layout, true, true);
            }
            assert_eq!(seen.len(), ids.len());
            assert_eq!(state.detail_offset, max);
            let last = build(&state);
            let viewport = node(&last, "HubProjectDetailsScroll").unwrap().computed_rect;
            let tools = node(&last, "HubDetailActions").unwrap().computed_rect;
            assert!(tools.y >= viewport.y && tools.y + tools.height <= viewport.y + viewport.height - 4.0 * dpi);
            assert!(hit(&last, "HubRemoveRecordBtn"));
            state.detail_offset = max - 1;
            let previous = build(&state);
            let tools = node(&previous, "HubDetailActions").unwrap().computed_rect;
            assert!(tools.y + tools.height > viewport.y + viewport.height - 4.0 * dpi);
            state.detail_offset = 0;
            state.set_focus("HubRunPlayerBtn");
            for id in ["HubRetryLaunch", "HubOpenLogs"].into_iter().chain(ids) {
                let layout = build(&state);
                input::key(&mut state, &layout, &Key::Named(NamedKey::Tab), ModifiersState::empty(), None);
                assert_eq!(state.focus, id);
                assert!(hit(&build(&state), id), "{id} did not scroll into view");
            }
            for id in ids[..ids.len() - 1].iter().rev().copied().chain(["HubOpenLogs", "HubRetryLaunch"]) {
                let layout = build(&state);
                input::key(&mut state, &layout, &Key::Named(NamedKey::Tab), ModifiersState::SHIFT, None);
                assert_eq!(state.focus, id);
                assert!(hit(&build(&state), id), "{id} did not scroll back into view");
            }
            state.detail_offset = max;
            state.engine_menu = false;
            state.diagnostics.clear();
            let clamped = build(&state);
            assert!(clamped.detail_scroll.as_ref().unwrap().offset < max);
            assert!(hit(&clamped, "HubRemoveRecordBtn"));
            state.engine_menu = true;
            state.diagnostics.insert(root.clone(), failure.clone());
        }
    }

    #[test]
    fn compact_navigation_and_inline_menu_at_high_dpi() {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        let build = |state: &State, hover: Option<&str>| shell::build(state, [1260, 900], 1.5, hover);
        state.set_focus("Nav_Installs");
        let status = |layout: &Layout| match &node(layout, "HubStatusBar").unwrap().kind {
            WidgetKind::Label { text, .. } => text.clone(), _ => unreachable!(),
        };
        assert_eq!(status(&build(&state, None)), "Navigation · Engine Installs (0 registered)");
        assert_eq!(status(&build(&state, Some("Nav_Projects"))), "Navigation · Projects (2 recent, 0 discovered)");
        assert_eq!(status(&build(&state, Some("HubRefreshBtn"))), "Action · Refresh Projects, Installs & Scan Folders (F5)");
        let path = &state.snapshot.recent[0].entry.root;
        assert!(status(&build(&state, Some("ProjRow_0"))).ends_with(&crate::path_fmt::display_path(path)));
        assert!(!status(&build(&state, Some("ProjMenu_0"))).contains(r"\\?\"));
        input::activate(&mut state, "ProjMenu_1");
        let narrow = shell::build(&state, [640, 480], 1.0, None);
        assert!(!narrow.actionable("ProjRow_0"));
        assert!(hit(&narrow, "ProjRow_1") && hit(&narrow, "ProjMenuRemove_1"));
        input::key(&mut state, &narrow, &Key::Named(NamedKey::Escape), ModifiersState::empty(), None);
        assert_eq!(state.focus, "ProjMenu_1");
        input::activate(&mut state, "ProjMenu_0");
        let layout = build(&state, None);
        assert_eq!(node(&layout, "HubNavigation").unwrap().computed_rect.width, 84.0);
        let menu = node(&layout, "HubRowMenu").unwrap().computed_rect;
        let row = node(&layout, "ProjRow_0").unwrap().computed_rect;
        assert_eq!(menu.height, 42.0);
        assert_eq!(menu.x + menu.width, row.x + row.width);
        for id in ["ProjMenuPin_0", "ProjMenuPlayer_0", "ProjMenuCache_0", "ProjMenuReveal_0", "ProjMenuRemove_0"] {
            assert!(hit(&layout, id));
            input::key(&mut state, &layout, &Key::Named(NamedKey::Tab), ModifiersState::empty(), None);
            assert_eq!(state.focus, id);
        }
        input::key(&mut state, &layout, &Key::Named(NamedKey::Escape), ModifiersState::empty(), None);
        assert!(state.row_menu.is_none());
        assert_eq!(state.focus, "ProjMenu_0");
        input::activate(&mut state, "ProjMenu_0");
        input::activate(&mut state, "ProjMenuRemove_0");
        assert!(state.row_menu.is_none());
        assert!(matches!(state.modal, Some(Modal::Path { kind: Prompt::Remove, .. })));

        state.modal = None;
        let other = state.snapshot.recent.pop().unwrap();
        state.snapshot.discovered.push(other);
        let narrow = shell::build(&state, [640, 480], 1.0, None);
        assert!(hit(&narrow, "ProjRow_0") && hit(&narrow, "ProjRow_1"));
        for name in ["one", "two"] {
            install(&mut state, name, "2.0.0");
            state.snapshot.catalog.scan_dirs.push(fixture.0.join(name));
        }
        for page in [Page::Installs, Page::Scans] {
            state.page = page;
            let layout = build(&state, None);
            let mut ids = std::collections::HashSet::new();
            assert!(layout.tree.iter().all(|(_, node)| ids.insert(&node.name)));
            for index in 0..2 {
                let id = if page == Page::Installs { format!("HubInstall_{index}::role_editor") } else { format!("HubScanRoot_{index}::path") };
                assert!(node(&layout, &id).is_some());
            }
        }
    }

    fn pinning_state(fixture: &Fixture) -> State {
        let mut state = fixture.state();
        let entries = state.snapshot.recent.iter_mut().enumerate().map(|(index, row)| {
            row.entry.registered_at = 10 - index as u64;
            row.entry.clone()
        }).collect::<Vec<_>>();
        state.store.update(|catalog| { catalog.entries = entries; Ok(()) }).unwrap();
        state
    }

    fn click(state: &mut State, layout: &Layout, id: &str) {
        let rect = node(layout, id).unwrap().computed_rect;
        let target = layout.hit(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0).unwrap();
        assert_eq!(target, id);
        input::activate_in_layout(state, layout, &target);
    }

    #[test]
    fn pinning_ui_stale_layout_keeps_root_and_explicit_value() {
        let fixture = Fixture::new();
        let mut state = pinning_state(&fixture);
        let build = |state: &State| shell::build(state, [640, 480], 1.0, None);
        let target = state.snapshot.recent[1].entry.root.clone();
        let other = state.snapshot.recent[0].entry.root.clone();
        let layout = build(&state);
        click(&mut state, &layout, "ProjMenu_1");
        let stale = build(&state);

        let lock = state.store.lock().unwrap();
        click(&mut state, &stale, "ProjMenuPin_1");
        assert!(state.notice.contains("StateBusy"), "{}", state.notice);
        assert_eq!(state.focus, "ProjMenuPin_1");
        assert_eq!(state.row_menu.as_ref(), Some(&target));
        assert!(state.store.load().unwrap().entries.iter().all(|entry| !entry.pinned));
        drop(lock);

        // A refresh can move the root and change its pin state before input reaches the old layout.
        state.store.update(|catalog| {
            let index = catalog.lookup(&target).unwrap();
            catalog.entries[index].pinned = true;
            Ok(())
        }).unwrap();
        state.snapshot.catalog = state.store.load().unwrap();
        state.snapshot.recent.swap(0, 1);
        state.snapshot.recent[0].entry.pinned = true;
        click(&mut state, &stale, "ProjMenuPin_1");
        let catalog = state.store.load().unwrap();
        assert!(catalog.entries[catalog.lookup(&target).unwrap()].pinned);
        assert!(!catalog.entries[catalog.lookup(&other).unwrap()].pinned);
        assert_eq!(state.selected.as_ref(), Some(&target));
        assert_eq!(state.focus, "ProjMenu_0");
        assert!(state.row_menu.is_none());

        let layout = build(&state);
        click(&mut state, &layout, "ProjMenu_0");
        let stale = build(&state);
        state.store.update(|catalog| { catalog.entries.retain(|entry| entry.root != target); Ok(()) }).unwrap();
        click(&mut state, &stale, "ProjMenuPin_0");
        assert!(state.notice.contains("ProjectNotRegistered"), "{}", state.notice);
        assert_eq!(state.focus, "HubPinnedOnly");
        assert!(state.selected.is_none());
        assert!(state.row_menu.is_none());
        assert_eq!(state.store.load().unwrap().entries[0].root, other);
    }

    #[test]
    fn pinning_ui_focus_filter_and_menu_geometry() {
        for (size, dpi) in [([1120, 720], 1.0), ([680, 560], 1.0), ([640, 480], 1.0), ([960, 720], 1.5), ([760, 480], 1.0)] {
            let fixture = Fixture::new();
            let mut state = pinning_state(&fixture);
            state.snapshot.recent[0].entry.name = "长中文工程名称".repeat(20);
            let build = |state: &State| shell::build(state, size, dpi, None);
            let key = |state: &mut State, key, mods| {
                let layout = build(state);
                input::key(state, &layout, &Key::Named(key), mods, None)
            };
            let missing = state.snapshot.recent[1].entry.root.clone();
            state.set_focus("HubSearchInput");
            key(&mut state, NamedKey::Tab, ModifiersState::empty());
            assert_eq!(state.focus, "HubPinnedOnly", "{size:?}");
            let layout = build(&state);
            let toggle = node(&layout, "HubPinnedOnly").unwrap();
            let rect = toggle.computed_rect;
            assert!(rect.width >= 104.0 * dpi && rect.height >= 27.0 * dpi);
            assert_eq!(toggle.style.border_color, shell::FOCUS_PINK);
            assert_eq!(layout.hit(rect.x + 1.0, rect.y + 1.0).as_deref(), Some("HubPinnedOnly"));
            assert!(hit(&layout, "ProjQuick_0"));
            if size == [760, 480] {
                let commands = node(&layout, "HubProjectToolbarCommands").unwrap();
                assert!(commands.computed_rect.y > rect.y);
                assert_eq!(node(&layout, "HubRefreshBtn").unwrap().computed_rect.y, node(&layout, "HubAddBtn").unwrap().computed_rect.y);
            }
            key(&mut state, NamedKey::Tab, ModifiersState::empty());
            assert!(matches!(state.focus.as_str(), "HubRefreshBtn" | "HubAddBtn"));
            key(&mut state, NamedKey::Tab, ModifiersState::SHIFT);
            assert_eq!(state.focus, "HubPinnedOnly");
            key(&mut state, NamedKey::Enter, ModifiersState::empty());
            let layout = build(&state);
            assert!(matches!(node(&layout, "HubPinnedOnly").unwrap().kind, WidgetKind::Toggle { checked: true, .. }));
            assert!(matches!(&node(&layout, "HubNoMatch").unwrap().kind, WidgetKind::Label { text, .. } if text == "No pinned projects yet"));
            assert!(node(&layout, "HubClearSearch").is_none());
            key(&mut state, NamedKey::Space, ModifiersState::empty());
            assert!(!state.snapshot.catalog.pinned_only);

            for expanded in [true, false] {
                state.detail = expanded;
                state.offset = 0;
                let layout = build(&state);
                click(&mut state, &layout, "HubAddBtn");
                let layout = build(&state);
                assert!(hit(&layout, "HubAddFolder") && hit(&layout, "HubAddManifest"));
                input::scroll(&mut state, &layout, false, true);
                let layout = build(&state);
                assert!(hit(&layout, "ProjQuick_1"));
                click(&mut state, &layout, "ProjMenu_1");
                assert_eq!(state.detail, expanded);
                let layout = build(&state);
                assert!(hit(&layout, "ProjMenuPin_1") && hit(&layout, "ProjMenuRemove_1"));
                assert_eq!(node(&layout, "HubRowMenu::1").is_some(), size == [760, 480]);
                key(&mut state, NamedKey::Tab, ModifiersState::empty());
                assert_eq!(state.focus, "ProjMenuPin_1");
                key(&mut state, NamedKey::Escape, ModifiersState::empty());
                assert_eq!(state.focus, "ProjMenu_1");
                assert!(state.row_menu.is_none());
            }
            key(&mut state, NamedKey::Enter, ModifiersState::empty());
            key(&mut state, NamedKey::Tab, ModifiersState::empty());
            key(&mut state, NamedKey::Space, ModifiersState::empty());
            assert_eq!(state.selected.as_ref(), Some(&missing));
            assert_eq!(state.focus, "ProjMenu_0");
            let layout = build(&state);
            let pin = node(&layout, "ProjRow_0::pin").unwrap();
            assert_eq!(pin.accessible_label.as_deref(), Some("Pinned project"));
            let rect = pin.computed_rect;
            assert_eq!(layout.hit(rect.x + 1.0, rect.y + 1.0).as_deref(), Some("ProjRow_0"));
            click(&mut state, &layout, "HubPinnedOnly");
            state.set_query("does not match".into());
            let layout = build(&state);
            assert!(matches!(&node(&layout, "HubNoMatch").unwrap().kind, WidgetKind::Label { text, .. } if text == "No pinned projects match your search"));
            click(&mut state, &layout, "HubShowAllProjects");
            assert_eq!(state.query, "does not match");
            assert!(!state.snapshot.catalog.pinned_only);
            let layout = build(&state);
            click(&mut state, &layout, "HubPinnedOnly");
            let layout = build(&state);
            click(&mut state, &layout, "HubClearSearch");
            assert!(state.snapshot.catalog.pinned_only && state.query.is_empty());
            assert!(state.selected_row().is_none());
            state.set_query("Moved".into());
            let layout = build(&state);
            click(&mut state, &layout, "ProjMenu_0");
            state.set_focus("HubSearchInput");
            key(&mut state, NamedKey::Escape, ModifiersState::empty());
            assert!(state.query.is_empty() && state.snapshot.catalog.pinned_only);
            assert_eq!(state.row_menu.as_ref(), Some(&missing));
            assert_eq!(state.focus, "HubSearchInput");
            let layout = build(&state);
            click(&mut state, &layout, "ProjMenuPin_0");
            assert_eq!(state.focus, "HubPinnedOnly");
            assert!(state.selected_row().is_none() && state.row_menu.is_none());
            state.set_focus("ProjRow_0");
            input::key(&mut state, &layout, &Key::Named(NamedKey::Enter), ModifiersState::empty(), None);
            assert!(state.modal.is_none() && state.active.is_empty());
        }
    }

    #[test]
    fn primary_row_and_quick_share_recovery_and_launch_roles() {
        let fixture = Fixture::new();
        let mut state = fixture.state();
        let build = |state: &State| shell::build(state, [840, 600], 1.0, None);
        let enter = |state: &mut State, id, mods| {
            state.set_focus(id);
            let layout = build(state);
            input::key(state, &layout, &Key::Named(NamedKey::Enter), mods, None);
        };
        let layout = build(&state);
        let order = layout.focus;
        assert_eq!(&order[..4], &["Nav_Projects", "Nav_Installs", "Nav_ScanDirs", "HubRefreshBtn"]);
        assert_eq!(&order[order.len() - 3..], &["HubMinimize", "HubMaximize", "HubClose"]);
        let new = order.iter().position(|id| id == "HubNewProjectBtn").unwrap();
        assert_eq!(order[new + 1], "ProjRow_0");
        for id in ["ProjRow_1", "ProjQuick_1"] {
            enter(&mut state, id, ModifiersState::empty());
            assert!(matches!(state.modal.take(), Some(Modal::Path { kind: Prompt::Relocate, .. })));
        }
        install(&mut state, "wrong", "3.0.0");
        for id in ["ProjRow_0", "ProjQuick_0"] {
            state.page = Page::Projects;
            enter(&mut state, id, ModifiersState::empty());
            assert!(state.page == Page::Installs);
            assert_eq!(state.focus, "HubAddEngineBtn");
        }
        state.page = Page::Projects;
        let root = state.snapshot.recent[0].entry.root.clone();
        let scene = root.join("Main.mscene.ron");
        fs::remove_file(&scene).unwrap();
        let row = &state.snapshot.recent[0];
        assert!(matches!(row.scene(&state, false), Ok(std::borrow::Cow::Borrowed(_))));
        assert_eq!(row.scene(&state, true).unwrap_err().code, "StartupSceneMissing");
        enter(&mut state, "ProjRow_0", ModifiersState::SHIFT);
        assert!(matches!(state.modal.take(), Some(Modal::Path { kind: Prompt::Scene, .. })));
        fs::write(&scene, "fixture").unwrap();
        install(&mut state, "first", "2.0.0");
        install(&mut state, "second", "2.0.0");
        enter(&mut state, "ProjRow_0", ModifiersState::empty());
        assert_eq!(state.focus, "HubProjEnginePickBtn");
        assert!(state.engine_menu);
        assert!(state.active.is_empty());

        for (mods, role) in [(ModifiersState::empty(), Role::Editor), (ModifiersState::SHIFT, Role::Player)] {
            let mut state = fixture.state();
            install(&mut state, "available", "2.0.0");
            enter(&mut state, "ProjRow_0", mods);
            assert!(state.active.contains(&root));
            enter(&mut state, "ProjRow_0", ModifiersState::empty());
            let deadline = Instant::now() + Duration::from_secs(3);
            while !state.diagnostics.contains_key(&root) {
                assert!(Instant::now() < deadline, "timed out waiting for the launch preflight");
                state.poll();
                thread::sleep(Duration::from_millis(5));
            }
            let error = &state.diagnostics[&root].error;
            assert_eq!(error.code, "EngineUnavailable");
            assert!(error.message.ends_with(&format!("no usable {} installation", role.flag())));
        }
    }
}
