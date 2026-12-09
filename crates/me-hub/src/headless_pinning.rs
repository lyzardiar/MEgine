//! HPIN-06 exercises the window's project controls in four offscreen viewports.

use super::{Review, check, io, node, verify_error, wait};
use crate::{catalog::Store, input, renderer::Renderer, shell::{self, Layout}, state::{Page, State}};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectTemplate, Result, SCHEMA_VERSION, atomic_ron, unique_id};
use me_ui::{UiNode, UiRect, WidgetKind};
use serde::Serialize;
use std::{fs::{self, File}, io::Write, path::{Path, PathBuf}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

const PINNED_ONLY: &str = "HubPinnedOnly";
const SEARCH: &str = "HubSearchInput";
const SHOW_ALL: &str = "HubShowAllProjects";
const CLEAR_SEARCH: &str = "HubClearSearch";
const NAME_WORD: &str = "星河选名";
const PATH_WORD: &str = "路径专用 B";
const NONE_WORD: &str = "无匹配搜索词";

pub fn verify_pinning(store: Store, output: &Path) -> Result<()> {
    let run = format!("hpin06-{}", unique_id()?);
    let output = output.join(&run);
    io(&output, fs::create_dir_all(&output))?;
    let output = io(&output, output.canonicalize())?;
    let state_root = store.dir.join(&run);
    io(&state_root, fs::create_dir_all(&state_root))?;
    println!("HPIN-06 evidence: {}", output.display());
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| verify_error(err.to_string()))?;
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut failed = Vec::new();
    for (tag, size, dpi) in [
        ("1120x720-100", [1120, 720], 1.0),
        ("680x560-100", [680, 560], 1.0),
        ("640x480-100", [640, 480], 1.0),
        ("640x480-150", [960, 720], 1.5),
    ] {
        let dir = output.join(tag);
        io(&dir, fs::create_dir(&dir))?;
        let path = dir.join("trace.ronl");
        let mut scenario = Scenario {
            review: Review { gpu: &gpu, renderer: &mut renderer, root: &dir, size, dpi, shots: 0 },
            trace: io(&path, File::create(&path))?,
            path,
        };
        let store = Store::new(state_root.join(tag));
        scenario.record("viewport", Viewport { physical_size: size, dpi, logical_size: size.map(|n| n as f32 / dpi), state_dir: &store.dir })?;
        match scenario.run(store) {
            Ok(()) => {
                scenario.record("passed", scenario.review.shots)?;
                println!("HPIN-06 {tag}: PASS ({} captures)", scenario.review.shots);
            }
            Err(err) => {
                scenario.record("failed", err.to_string())?;
                eprintln!("HPIN-06 {tag}: {err}");
                failed.push(tag);
            }
        }
    }
    check(failed.is_empty(), &format!("HPIN-06 failed at {}. Evidence: {}", failed.join(", "), output.display()))
}

#[derive(Serialize)]
struct Viewport<'a> {
    physical_size: [u32; 2],
    logical_size: [f32; 2],
    dpi: f32,
    state_dir: &'a Path,
}

#[derive(Serialize)]
struct Fixture {
    a: PathBuf,
    b: PathBuf,
    c: PathBuf,
    missing: PathBuf,
    discovered: PathBuf,
}

impl Fixture {
    fn new(store: &Store) -> Result<Self> {
        let projects = store.dir.join("工程夹具");
        let scan = projects.join("扫描目录");
        let a = project(&projects.join("中文 空格 超长路径用于验证图钉占位").join("第二层路径 长目录用于验证文字裁切").join("工作区 A"),
            &format!("{NAME_WORD} 超长中文工程名称验证图钉与操作按钮 {}", "中文 工程界面".repeat(14)))?;
        let b = project(&projects.join(PATH_WORD), "工程乙")?;
        let c = project(&projects.join("普通项目 C"), "工程丙")?;
        let missing = project(&projects.join("缺失项目 M"), "曾登记的缺失工程")?;
        let discovered = project(&scan.join("发现候选 D"), "未登记的发现候选")?;
        store.update(|catalog| {
            catalog.scan_dirs.push(scan);
            for (project, registered_at) in [(&a, 20), (&b, 30), (&c, 40), (&missing, 10)] {
                let (entry, _) = catalog.register(project);
                let index = catalog.lookup(&entry.root).ok_or_else(|| verify_error("fixture registration missing"))?;
                catalog.entries[index].registered_at = registered_at;
            }
            Ok(())
        })?;
        let moved = missing.root.with_file_name("暂移的缺失工程");
        io(&missing.root, fs::rename(&missing.root, &moved))?;
        Ok(Self { a: a.root, b: b.root, c: c.root, missing: missing.root, discovered: discovered.root })
    }
}

fn project(root: &Path, name: &str) -> Result<Project> {
    io(root, fs::create_dir_all(root))?;
    let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name: name.into(), engine_version: "1.0.0".into(),
        engine_build: None, template: Some(ProjectTemplate::Canvas2D), startup_scene: "assets/main.mescene".into(), script_entry: String::new(), scenes: None };
    atomic_ron(&root.join(PROJECT_FILE), &manifest, true)?;
    Project::open(root)
}

struct Scenario<'a> {
    review: Review<'a>,
    trace: File,
    path: PathBuf,
}

impl Scenario<'_> {
    fn run(&mut self, store: Store) -> Result<()> {
        let fixture = Fixture::new(&store)?;
        self.record("fixture", &fixture)?;
        let mut state = State::new(store, true);
        let result = self.exercise(&mut state, &fixture);
        if result.is_err() {
            let capture = self.shot(&state, "failure");
            if let Err(err) = capture { self.record("failure_capture", err.to_string())?; }
        }
        result
    }

    fn exercise(&mut self, state: &mut State, fx: &Fixture) -> Result<()> {
        wait(state, |s| s.snapshot.recent.len() == 4 && s.snapshot.discovered.len() == 1, "pinning fixture snapshot")?;
        self.rows(state, &[&fx.c, &fx.b, &fx.a, &fx.missing, &fx.discovered])?;
        self.toolbar(state, fx)?;
        self.discovery_and_missing(state, fx)?;

        let before = self.open_row_menu(state, &fx.a, false)?;
        self.menu_label(state, before, "Pin Project")?;
        for id in [format!("ProjQuick_{before}"), format!("ProjMenuCache_{before}")] { self.hit(state, &id)?; }
        self.shot(state, "pin-menu")?;
        let layout = self.review.layout(state);
        let trigger = format!("ProjMenu_{before}");
        let first = layout.focus.iter().position(|id| id == &trigger).ok_or_else(|| verify_error("menu trigger missing from focus ring"))? + 1;
        let menu_focus = ["ProjMenuPin", "ProjMenuPlayer", "ProjMenuCache", "ProjMenuReveal", "ProjMenuRemove"].map(|id| format!("{id}_{before}"));
        check(layout.focus.get(first..first + menu_focus.len()) == Some(menu_focus.as_slice()), &format!("incorrect menu focus ring: {:?}", layout.focus))?;
        for id in &menu_focus {
            self.hit(state, id)?;
            self.named(state, NamedKey::Tab)?;
            self.focus(state, id)?;
        }
        self.named(state, NamedKey::Escape)?;
        self.menu_closed(state, &trigger, Some(&fx.a))?;
        self.open_row_menu(state, &fx.a, true)?;
        self.named(state, NamedKey::Tab)?;
        self.focus(state, &format!("ProjMenuPin_{before}"))?;
        self.named(state, NamedKey::Enter)?;
        self.rows(state, &[&fx.a, &fx.c, &fx.b, &fx.missing, &fx.discovered])?;
        check(before > 0, "pin fixture did not cross a row")?;
        self.menu_closed(state, "ProjMenu_0", Some(&fx.a))?;
        self.hit(state, "ProjMenu_0")?;
        self.marker(state, 0)?;
        self.hit(state, "ProjQuick_0")?;
        self.shot(state, "reordered-focus")?;

        let b = self.open_row_menu(state, &fx.b, false)?;
        self.click(state, &format!("ProjMenuPin_{b}"))?;
        self.rows(state, &[&fx.b, &fx.a, &fx.c, &fx.missing, &fx.discovered])?;
        self.click(state, PINNED_ONLY)?;
        self.rows(state, &[&fx.b, &fx.a])?;
        self.open_row_menu(state, &fx.b, false)?;
        self.search(state, NAME_WORD)?;
        self.rows(state, &[&fx.a])?;
        self.menu_closed(state, SEARCH, None)?;
        self.no_hidden_launch(state)?;
        self.search(state, "路径专用 b")?;
        self.rows(state, &[&fx.b])?;
        self.focus(state, SEARCH)?;
        self.shot(state, "path-search")?;
        self.search(state, "工程丙")?;
        self.empty_label(state, "No pinned projects match your search")?;
        self.shot(state, "no-pinned-search-match")?;
        self.click(state, SHOW_ALL)?;
        check(state.query == "工程丙" && !state.snapshot.catalog.pinned_only, "Show All Projects did not preserve search and turn off the filter")?;
        self.rows(state, &[&fx.c])?;
        self.click(state, PINNED_ONLY)?;
        self.click(state, CLEAR_SEARCH)?;
        check(state.query.is_empty() && state.snapshot.catalog.pinned_only, "Clear Search did not clear the query and preserve the filter")?;
        self.rows(state, &[&fx.b, &fx.a])?;

        let b = self.open_row_menu(state, &fx.b, false)?;
        self.menu_label(state, b, "Unpin Project")?;
        self.named(state, NamedKey::Tab)?;
        self.focus(state, &format!("ProjMenuPin_{b}"))?;
        self.named(state, NamedKey::Space)?;
        self.rows(state, &[&fx.a])?;
        self.hidden(state)?;
        self.search(state, NAME_WORD)?;
        self.open_row_menu(state, &fx.a, false)?;
        self.menu_label(state, 0, "Unpin Project")?;
        self.click(state, "ProjMenuPin_0")?;
        self.rows(state, &[])?;
        self.hidden(state)?;
        self.empty_label(state, "No pinned projects yet")?;
        check(state.query == NAME_WORD, "unpin changed the search")?;
        self.shot(state, "no-pinned-projects")?;
        self.click(state, SHOW_ALL)?;
        self.rows(state, &[&fx.a])?;
        self.search(state, NONE_WORD)?;
        self.empty_label(state, "No projects match")?;
        self.named(state, NamedKey::Escape)?;
        self.rows(state, &[&fx.c, &fx.b, &fx.a, &fx.missing, &fx.discovered])
    }

    fn toolbar(&mut self, state: &mut State, fx: &Fixture) -> Result<()> {
        self.search(state, NAME_WORD)?;
        self.named(state, NamedKey::Tab)?;
        self.focus(state, PINNED_ONLY)?;
        let layout = self.review.layout(state);
        let pin = node(&layout, PINNED_ONLY)?;
        let search = node(&layout, SEARCH)?;
        let rect = pin.computed_rect;
        check(rect.width >= 104.0 * self.review.dpi - 0.1 && rect.height >= 27.0 * self.review.dpi - 0.1
            && (search.computed_rect.y - rect.y).abs() < 4.0 * self.review.dpi, "Pinned Only below minimum size or off the search row")?;
        let next = if self.review.size[0] as f32 / self.review.dpi < 760.0 { "HubRefreshBtn" } else { "HubAddBtn" };
        self.named(state, NamedKey::Tab)?;
        self.focus(state, next)?;
        self.key(state, Key::Named(NamedKey::Tab), ModifiersState::SHIFT, None)?;
        self.focus(state, PINNED_ONLY)?;
        self.named(state, NamedKey::Enter)?;
        self.rows(state, &[])?;
        self.focus(state, PINNED_ONLY)?;
        let layout = self.review.layout(state);
        let pin = node(&layout, PINNED_ONLY)?;
        check(matches!(&pin.kind, WidgetKind::Toggle { label, checked: true } if label == "Pinned Only")
            && pin.style.border_color == shell::FOCUS_PINK && pin.style.fill_color == shell::SELECTED, "selected filter lacks check state, fill, or focus outline")?;
        check(matches!(&node(&layout, SEARCH)?.kind, WidgetKind::TextInput { value, .. } if value == NAME_WORD), "selected filter obscured or replaced query text")?;
        self.shot(state, "toolbar-filter-on")?;
        self.named(state, NamedKey::Space)?;
        self.rows(state, &[&fx.a])?;
        self.focus(state, PINNED_ONLY)?;
        self.click(state, PINNED_ONLY)?;
        self.rows(state, &[])?;
        self.click(state, SHOW_ALL)?;
        self.rows(state, &[&fx.a])?;
        self.key(state, Key::Character("f".into()), ModifiersState::CONTROL, None)?;
        self.focus(state, SEARCH)?;
        self.named(state, NamedKey::Escape)?;
        self.rows(state, &[&fx.c, &fx.b, &fx.a, &fx.missing, &fx.discovered])
    }

    fn discovery_and_missing(&mut self, state: &mut State, fx: &Fixture) -> Result<()> {
        if self.review.size[0] as f32 / self.review.dpi < 760.0 {
            if state.detail { self.click(state, "HubDetailsToggle")?; }
            self.click(state, "HubDetailsToggle")?;
            check(state.detail, "details drawer did not expand")?;
            self.hit(state, PINNED_ONLY)?;
            let index = self.open_row_menu(state, &fx.a, false)?;
            self.hit(state, &format!("ProjMenuPin_{index}"))?;
            self.shot(state, "expanded-details-menu")?;
            self.named(state, NamedKey::Escape)?;
            self.click(state, "HubDetailsToggle")?;
            check(!state.detail, "details drawer did not fold")?;
            self.click(state, "HubAddBtn")?;
            for id in ["HubAddFolder", "HubAddManifest", PINNED_ONLY] { self.hit(state, id)?; }
            self.shot(state, "folded-details-add-menu")?;
            self.named(state, NamedKey::Escape)?;
            check(!state.add_menu, "Esc did not close Add menu")?;
        }
        let d = self.open_row_menu(state, &fx.discovered, false)?;
        let layout = self.review.layout(state);
        check(node(&layout, &format!("ProjMenuPin_{d}")).is_err(), "discovered project has a pin command")?;
        self.hit(state, &format!("ProjImport_{d}"))?;
        self.shot(state, "discovered-menu")?;
        self.named(state, NamedKey::Escape)?;
        let m = self.open_row_menu(state, &fx.missing, false)?;
        self.menu_label(state, m, "Pin Project")?;
        let quick = format!("ProjQuick_{m}");
        let layout = self.hit(state, &quick)?;
        check(matches!(&node(&layout, &quick)?.kind, WidgetKind::Button { label, .. } if label == "Relocate…")
            && state.selected_row().is_some_and(|row| row.project.as_ref().is_err_and(|err| err.code == "ProjectMissing")), "missing fixture lost its Relocate action")?;
        check(!self.review.layout(state).actionable(&format!("ProjMenuCache_{m}")), "missing project can manage cache")?;
        self.click(state, &format!("ProjMenuPin_{m}"))?;
        self.menu_closed(state, "ProjMenu_0", Some(&fx.missing))?;
        self.marker(state, 0)?;
        self.click(state, PINNED_ONLY)?;
        self.rows(state, &[&fx.missing])?;
        self.open_row_menu(state, &fx.missing, false)?;
        self.menu_label(state, 0, "Unpin Project")?;
        self.shot(state, "missing-pinned")?;
        self.click(state, "ProjMenuPin_0")?;
        self.rows(state, &[])?;
        self.focus(state, PINNED_ONLY)?;
        self.click(state, SHOW_ALL)?;
        self.rows(state, &[&fx.c, &fx.b, &fx.a, &fx.missing, &fx.discovered])
    }

    fn search(&mut self, state: &mut State, query: &str) -> Result<()> {
        self.click(state, SEARCH)?;
        self.key(state, Key::Character("a".into()), ModifiersState::CONTROL, None)?;
        self.key(state, Key::Character(query.into()), ModifiersState::empty(), Some(query))?;
        check(state.query == query, "production search input did not receive text")
    }

    fn open_row_menu(&mut self, state: &mut State, root: &Path, keyboard: bool) -> Result<usize> {
        let index = state.visible_rows().position(|(_, row)| row.entry.root == root).ok_or_else(|| verify_error(format!("missing row for {}", root.display())))?;
        let trigger = format!("ProjMenu_{index}");
        self.reveal_trigger(state, root, index, &trigger)?;
        if keyboard {
            let row = format!("ProjRow_{index}");
            self.click(state, &row)?;
            self.reveal_trigger(state, root, index, &trigger)?;
            for _ in 0..self.review.layout(state).focus.len() {
                if state.focus == trigger { break; }
                self.named(state, NamedKey::Tab)?;
            }
            self.focus(state, &trigger)?;
            self.named(state, NamedKey::Enter)?;
        } else {
            self.click(state, &trigger)?;
        }
        check(state.row_menu.as_deref() == Some(root) && state.selected.as_deref() == Some(root), "row menu bound to the wrong root")?;
        self.hit(state, &trigger)?;
        Ok(index)
    }

    fn reveal_trigger(&mut self, state: &mut State, root: &Path, index: usize, trigger: &str) -> Result<()> {
        for _ in 0..=state.visible_rows().count() {
            let layout = self.review.layout(state);
            if layout.actionable(trigger) { return Ok(()); }
            let down = index >= layout.project_offset;
            let action = format!("list scroll down={down}");
            self.event(state, "before", &action, &layout, Some(root))?;
            input::scroll(state, &layout, false, down);
            self.after_input(state, &action)?;
        }
        Err(verify_error(format!("{trigger} did not scroll into view")))
    }

    fn menu_closed(&self, state: &State, trigger: &str, root: Option<&Path>) -> Result<()> {
        self.focus(state, trigger)?;
        let layout = self.review.layout(state);
        check(state.row_menu.is_none() && state.selected.as_deref() == root && layout_root(&layout, trigger) == root,
            "focus, menu or details retained a different project root")
    }

    fn hidden(&mut self, state: &mut State) -> Result<()> {
        self.menu_closed(state, PINNED_ONLY, None)?;
        check(state.offset == 0 && state.selected_row().is_none(), "hidden project retained its detail target or list anchor")?;
        self.no_hidden_launch(state)?;
        check(state.snapshot.catalog.pinned_only, "keyboard did not return to the pinned-only view")?;
        self.focus(state, PINNED_ONLY)
    }

    fn no_hidden_launch(&mut self, state: &mut State) -> Result<()> {
        let attempts = super::attempts(&state.store)?;
        // Enter on the focused filter can expose the old row, but must never activate that row.
        self.named(state, NamedKey::Enter)?;
        self.key(state, Key::Named(NamedKey::Enter), ModifiersState::SHIFT, None)?;
        check(state.page == Page::Projects && state.selected.is_none() && state.modal.is_none() && state.active.is_empty()
            && state.diagnostics.is_empty() && super::attempts(&state.store)? == attempts, "keyboard reached a hidden project")
    }

    fn rows(&mut self, state: &State, expected: &[&Path]) -> Result<()> {
        let rows = state.visible_rows().map(|(_, row)| row.entry.root.as_path()).collect::<Vec<_>>();
        self.record("rows", (expected, &rows, &state.query))?;
        check(rows == expected, &format!("wrong visible order: expected {expected:?}, got {rows:?}"))
    }

    fn focus(&self, state: &State, id: &str) -> Result<()> {
        let layout = self.review.layout(state);
        check(state.focus == id && layout.focused == id && layout.actionable(id), &format!("expected visible focus {id}, got {}", state.focus))
    }

    fn marker(&mut self, state: &State, index: usize) -> Result<()> {
        let id = format!("ProjRow_{index}::pin");
        let layout = self.review.layout(state);
        let mark = node(&layout, &id)?;
        self.record("marker", probe(&layout, mark))?;
        let rect = mark.computed_rect;
        let quick = node(&layout, &format!("ProjQuick_{index}"))?.computed_rect;
        check(!layout.actionable(&id) && mark.accessible_label.as_deref() == Some("Pinned project") && rect.width > 0.0 && rect.height > 0.0
            && rect.x + rect.width <= quick.x, "pin marker is inaccessible, actionable, or overlaps the primary action")
    }

    fn empty_label(&self, state: &State, label: &str) -> Result<()> {
        check(self.review.layout(state).tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.starts_with(label))),
            &format!("missing empty state: {label}"))
    }

    fn menu_label(&mut self, state: &State, index: usize, label: &str) -> Result<()> {
        let id = format!("ProjMenuPin_{index}");
        self.hit(state, &id)?;
        let layout = self.review.layout(state);
        let control = node(&layout, &id)?;
        let (width, height) = (control.computed_rect.width, control.computed_rect.height);
        check(matches!(&control.kind, WidgetKind::Button { label: text, .. } if text == label)
            && width >= 104.0 * self.review.dpi - 0.1 && height >= 24.0 * self.review.dpi - 0.1, &format!("invalid {label} target ({width}×{height})"))
    }

    fn hit(&mut self, state: &State, id: &str) -> Result<Layout> {
        let layout = self.review.layout(state);
        let target = node(&layout, id)?;
        let probes = probe(&layout, target);
        let hits = probes.center_hit.as_deref() == Some(id) && probes.edge_hit.as_deref() == Some(id);
        self.record("hit", probes)?;
        check(hits && layout.actionable(id), &format!("{id} center or edge is outside its actionable region"))?;
        Ok(layout)
    }

    fn click(&mut self, state: &mut State, id: &str) -> Result<()> {
        let layout = self.hit(state, id)?;
        let (x, y) = center(node(&layout, id)?.computed_rect);
        let hit = layout.hit(x, y).ok_or_else(|| verify_error(format!("missed click {id}")))?;
        let action = format!("click {hit}");
        self.event(state, "before", &action, &layout, layout_root(&layout, &hit))?;
        let effect = input::activate_in_layout(state, &layout, &hit);
        self.after_input(state, &action)?;
        check(effect.is_none(), &format!("unexpected window effect from {action}"))
    }

    fn named(&mut self, state: &mut State, key: NamedKey) -> Result<()> {
        self.key(state, Key::Named(key), ModifiersState::empty(), None)
    }

    fn key(&mut self, state: &mut State, key: Key, mods: ModifiersState, text: Option<&str>) -> Result<()> {
        let layout = self.review.layout(state);
        let action = format!("key {key:?} {mods:?} text={text:?}");
        self.event(state, "before", &action, &layout, layout_root(&layout, &state.focus))?;
        let effect = input::key(state, &layout, &key, mods, text);
        self.after_input(state, &action)?;
        check(effect.is_none(), &format!("unexpected window effect from {action}"))
    }

    fn after_input(&mut self, state: &mut State, action: &str) -> Result<()> {
        let layout = self.review.layout(state);
        state.offset = layout.project_offset;
        self.event(state, "after", action, &layout, None)
    }

    fn event(&mut self, state: &State, stage: &str, action: &str, layout: &Layout, root: Option<&Path>) -> Result<()> {
        self.record("input", InputTrace { stage, action, action_root: root, focus: &state.focus,
            focus_root: layout_root(layout, &state.focus), selected: state.selected.as_deref(), row_menu: state.row_menu.as_deref(),
            query: &state.query, detail_open: state.detail, add_menu: state.add_menu, offset: layout.project_offset, notice: &state.notice })
    }

    fn shot(&mut self, state: &State, name: &str) -> Result<()> {
        let layout = self.review.layout(state);
        let nodes = layout.tree.iter().filter(|(_, node)| node.name.starts_with("Proj") || node.name.starts_with("Hub")).map(|(_, node)| probe(&layout, node)).collect::<Vec<_>>();
        self.record("capture", CaptureTrace { file: format!("{name}.png"), nodes, focus: &state.focus, focus_ring: &layout.focus,
            selected: state.selected.as_deref(), row_menu: state.row_menu.as_deref(), rows: state.visible_rows().map(|(_, row)| row.entry.root.as_path()).collect() })?;
        self.review.capture(state, name)
    }

    fn record(&mut self, event: &str, value: impl Serialize) -> Result<()> {
        let line = ron::ser::to_string(&(event, value)).map_err(|err| verify_error(err.to_string()))?;
        io(&self.path, writeln!(self.trace, "{line}"))
    }
}

fn layout_root<'a>(layout: &'a Layout, id: &str) -> Option<&'a Path> {
    let (kind, index) = id.rsplit_once('_')?;
    if !kind.starts_with("Proj") { return None; }
    layout.project_root(index.parse().ok()?).map(PathBuf::as_path)
}

fn center(rect: UiRect) -> (f32, f32) { (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0) }

#[derive(Serialize)]
struct InputTrace<'a> {
    stage: &'a str,
    action: &'a str,
    action_root: Option<&'a Path>,
    focus: &'a str,
    focus_root: Option<&'a Path>,
    selected: Option<&'a Path>,
    row_menu: Option<&'a Path>,
    query: &'a str,
    detail_open: bool,
    add_menu: bool,
    offset: usize,
    notice: &'a str,
}

#[derive(Serialize)]
struct CaptureTrace<'a> {
    file: String,
    nodes: Vec<HitTrace<'a>>,
    focus: &'a str,
    focus_ring: &'a [String],
    selected: Option<&'a Path>,
    row_menu: Option<&'a Path>,
    rows: Vec<&'a Path>,
}

#[derive(Serialize)]
struct HitTrace<'a> {
    id: &'a str,
    text: Option<&'a str>,
    checked: Option<bool>,
    rect_px: [f32; 4],
    actionable: bool,
    fill: [f32; 4],
    border: [f32; 4],
    center: [f32; 2],
    center_hit: Option<String>,
    edge: [f32; 2],
    edge_hit: Option<String>,
}

fn probe<'a>(layout: &Layout, node: &'a UiNode) -> HitTrace<'a> {
    let rect = node.computed_rect;
    let (cx, cy) = center(rect);
    let ex = rect.x + (rect.width / 4.0).min(3.0);
    let text = match &node.kind {
        WidgetKind::Label { text, .. } => Some(text),
        WidgetKind::Button { label, .. } | WidgetKind::Toggle { label, .. } => Some(label),
        WidgetKind::TextInput { value, .. } => Some(value),
        _ => node.accessible_label.as_ref(),
    };
    let checked = match node.kind { WidgetKind::Toggle { checked, .. } => Some(checked), _ => None };
    HitTrace { id: &node.name, text: text.map(String::as_str), checked, rect_px: [rect.x, rect.y, rect.width, rect.height],
        actionable: layout.actionable(&node.name), fill: node.style.fill_color, border: node.style.border_color,
        center: [cx, cy], center_hit: layout.hit(cx, cy), edge: [ex, cy], edge_hit: layout.hit(ex, cy) }
}
