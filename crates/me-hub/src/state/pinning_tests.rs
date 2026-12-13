use super::*;
use me_project::{PROJECT_FILE, ProjectManifest, ProjectTemplate, SCHEMA_VERSION, atomic_ron, unique_id};
use std::{fs, time::{Duration, Instant, SystemTime}};

struct Fixture { root: PathBuf, store: Store }

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_36725027").join(unique_id().unwrap());
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        Self { store: Store::new(root.join("hub")), root }
    }

    fn project(&self, folder: &str, name: &str) -> Project {
        let root = self.root.join(folder);
        fs::create_dir(&root).unwrap();
        let manifest = ProjectManifest { schema_version: SCHEMA_VERSION, name: name.into(), engine_version: "1.2.3".into(), engine_build: None,
            template: Some(ProjectTemplate::Canvas2D), startup_scene: "Main.mscene.ron".into(), script_entry: String::new(), scenes: None };
        atomic_ron(&root.join(PROJECT_FILE), &manifest, false).unwrap();
        Project::open(&root).unwrap()
    }

    fn register(&self, projects: &[&Project]) {
        self.store.update(|catalog| {
            for project in projects { catalog.register(project); }
            catalog.scan_dirs.push(self.root.clone());
            Ok(())
        }).unwrap();
    }

    fn state(&self) -> State {
        let mut state = State::new(self.store.clone(), true);
        finish_refresh(&mut state);
        state
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match fs::remove_dir_all(&self.root) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(error) if Instant::now() >= deadline => {
                    if !thread::panicking() { panic!("{}: {error}", self.root.display()); }
                    return;
                }
                Err(_) => thread::sleep(Duration::from_millis(15)),
            }
        }
    }
}

fn finish_refresh(state: &mut State) {
    let deadline = Instant::now() + Duration::from_secs(6);
    state.verifying_engines = true;
    while state.verifying_engines {
        state.poll();
        assert!(Instant::now() < deadline, "refresh {} timed out", state.generation);
        if state.verifying_engines { thread::sleep(Duration::from_millis(10)); }
    }
    assert!(state.state_error.is_none(), "{:?}", state.state_error);
}

fn names(state: &State) -> Vec<&str> {
    state.visible_rows().map(|(_, row)| row.entry.name.as_str()).collect()
}

#[test]
fn new_project_is_visible_without_losing_the_anchor_on_later_refreshes() {
    let fixture = Fixture::new();
    let old = fixture.project("Old", "Old");
    fixture.register(&[&old]);
    fixture.store.update(|catalog| {
        catalog.entries[0].registered_at = 1;
        Ok(())
    }).unwrap();
    let mut state = fixture.state();
    let new = fixture.project("New", "New");
    fixture.store.update(|catalog| Ok(catalog.register(&new))).unwrap();
    state.set_focus("HubNewProjectBtn");
    state.select(new.root.clone());
    state.refresh_snapshot();
    finish_refresh(&mut state);
    assert_eq!(names(&state), ["New", "Old"]);
    assert_eq!(state.offset, 0);
    let layout = crate::shell::build(&state, [1120, 720], 1.0, None);
    assert!(layout.actionable("ProjRow_0"));
    assert_eq!(state.selected_row().unwrap().entry.root, new.root);

    state.offset = 1;
    state.refresh_snapshot();
    finish_refresh(&mut state);
    assert_eq!(state.offset, 1);
    assert_eq!(state.visible_rows().nth(state.offset).unwrap().1.entry.root, old.root);
}

#[test]
fn hpin_01_groups_sort_by_history_and_root_and_repeats_do_not_write() {
    let fixture = Fixture::new();
    let a = fixture.project("A", "A");
    let b = fixture.project("B", "B");
    let c = fixture.project("C", "C");
    let d = fixture.project("D", "D");
    let e = fixture.project("E", "E");
    let f = fixture.project("F", "F");
    fixture.register(&[&e, &c, &b, &d, &a]);
    let history = [(1, Some(5)), (2, Some(5)), (4, None), (4, None), (6, None)];
    fixture.store.update(|catalog| {
        for (project, (registered, opened)) in [&a, &b, &c, &d, &e].into_iter().zip(history) {
            let index = catalog.lookup(&project.root).unwrap();
            let entry = &mut catalog.entries[index];
            (entry.registered_at, entry.last_opened_at) = (registered, opened);
        }
        Ok(())
    }).unwrap();
    let mut state = fixture.state();
    assert_eq!(names(&state), ["A", "B", "E", "C", "D", "F"]);
    state.set_project_pinned(&d.root, true).unwrap();
    state.set_project_pinned(&b.root, true).unwrap();
    assert_eq!(names(&state), ["B", "D", "A", "E", "C", "F"]);
    state.set_project_pinned(&b.root, false).unwrap();
    assert_eq!(names(&state), ["D", "A", "B", "E", "C", "F"]);

    let path = fixture.store.path();
    fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000)).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let bytes = fs::read(&path).unwrap();
    state.set_project_pinned(&d.root, true).unwrap();
    state.set_pinned_only(false).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(state.set_project_pinned(&f.root, true).unwrap_err().code, "ProjectNotRegistered");
    finish_refresh(&mut state);
    let catalog = fixture.store.load().unwrap();
    for (project, expected) in [&a, &b, &c, &d, &e].into_iter().zip(history) {
        let entry = &catalog.entries[catalog.lookup(&project.root).unwrap()];
        assert_eq!((entry.registered_at, entry.last_opened_at), expected);
    }
}

#[test]
fn hpin_02_search_and_filter_intersect_and_clear_hidden_actions() {
    let fixture = Fixture::new();
    let a = fixture.project("A 文件夹", "ÉDIT 中文");
    let b = fixture.project("B ÉDIT 路径", "工程 B");
    let c = fixture.project("C", "édit 其它");
    let d = fixture.project("D", "édit 发现");
    fixture.register(&[&a, &b, &c]);
    let mut state = fixture.state();
    state.set_project_pinned(&a.root, true).unwrap();
    state.set_project_pinned(&b.root, true).unwrap();
    state.select(c.root.clone());
    state.row_menu = Some(c.root.clone());
    state.scene_overrides.insert(c.root.clone(), "Other.mscene.ron".into());
    state.detail_offset = 35;
    state.set_focus("HubPinnedOnly");
    state.set_query("éDiT".into());
    assert!(names(&state).contains(&d.manifest.name.as_str()));
    assert_eq!(state.visible_rows().count(), 4);
    state.set_pinned_only(true).unwrap();
    assert_eq!(state.visible_rows().count(), 2);
    assert!(names(&state).contains(&a.manifest.name.as_str()));
    assert!(names(&state).contains(&b.manifest.name.as_str()));
    assert!(state.selected.is_none() && state.row_menu.is_none() && state.override_path().is_none());
    assert!(!state.detail && state.detail_offset == 0 && state.offset == 0);
    assert_eq!(state.focus, "HubPinnedOnly");
    assert_eq!(state.query, "éDiT");
    state.select(c.root.clone());
    assert!(state.selected_row().is_none());
    state.launch(Role::Editor);
    state.retry();
    assert!(state.active.is_empty());
    state.set_focus("HubSearchInput");
    state.edit_text(Some("z"));
    assert_eq!(state.visible_rows().count(), 0);
    assert_eq!(state.rows(true).count(), 0);
    state.set_query(String::new());
    assert_eq!(state.visible_rows().count(), 2);
    assert!(state.snapshot.catalog.pinned_only);
    state.set_project_pinned(&a.root, false).unwrap();
    state.select(b.root.clone());
    state.set_focus("ProjMenu_0");
    state.set_project_pinned(&b.root, false).unwrap();
    assert_eq!(state.visible_rows().count(), 0);
    assert_eq!(state.focus, "HubPinnedOnly");
    assert!(state.selected.is_none());
    state.set_query("EDIT 不匹配".into());
    state.set_pinned_only(false).unwrap();
    assert_eq!(state.query, "EDIT 不匹配");
    finish_refresh(&mut state);
}

#[test]
fn hpin_03_reads_unmodified_schema_one_and_restores_persisted_fields() {
    let fixture = Fixture::new();
    let a = fixture.project("A 中文", "A");
    let b = fixture.project("B", "B");
    fixture.register(&[&a, &b]);
    let engine = fixture.root.join("Engine 旧");
    fixture.store.update(|catalog| {
        catalog.engines.push(engine.clone());
        let index = catalog.lookup(&a.root).unwrap();
        let entry = &mut catalog.entries[index];
        entry.registered_at = 13;
        entry.last_opened_at = Some(42);
        entry.engine = Some(engine.clone());
        Ok(())
    }).unwrap();
    let path = fixture.store.path();
    let old = fs::read_to_string(&path).unwrap().lines().filter(|line| {
        let line = line.trim_start();
        !line.starts_with("pinned:") && !line.starts_with("pinned_only:")
    }).collect::<Vec<_>>().join("\n") + "\n\n";
    assert!(old.contains("schema_version: 1"));
    fs::write(&path, &old).unwrap();
    let mut state = State::new(fixture.store.clone(), true);
    let first_frame = crate::shell::build(&state, [1120, 720], 1.0, None);
    assert!(first_frame.tree.iter().any(|(_, node)| node.name == "HubProjectsLoading"));
    assert!(!first_frame.tree.iter().any(|(_, node)| node.name == "HubEmpty" || node.name == "HubNoMatch"));
    assert!(!first_frame.actionable("HubPinnedOnly"));
    assert_eq!(fs::read(&path).unwrap(), old.as_bytes());
    finish_refresh(&mut state);
    assert!(!state.snapshot.catalog.pinned_only);
    assert!(state.snapshot.catalog.entries.iter().all(|entry| !entry.pinned));
    state.set_query("中文".into());
    assert_eq!(names(&state), ["A"]);
    assert_eq!(fs::read(&path).unwrap(), old.as_bytes());
    state.set_project_pinned(&b.root, true).unwrap();
    state.set_pinned_only(true).unwrap();
    finish_refresh(&mut state);
    drop(state);

    let mut state = State::new(fixture.store.clone(), true);
    assert!(state.projects_loading);
    finish_refresh(&mut state);
    let layout = crate::shell::build(&state, [1120, 720], 1.0, None);
    assert!(layout.actionable("HubPinnedOnly"));
    assert!(layout.tree.iter().any(|(_, node)| node.name == "HubPinnedOnly" && matches!(node.kind, me_ui::WidgetKind::Toggle { checked: true, .. })));
    assert!(state.query.is_empty());
    assert!(state.snapshot.catalog.pinned_only);
    assert_eq!(names(&state), ["B"]);
    let catalog = &state.snapshot.catalog;
    assert_eq!(catalog.entries[0].root, b.root);
    assert_eq!(catalog.scan_dirs, [fixture.root.clone()]);
    assert_eq!(catalog.engines, [engine.clone()]);
    let entry = &catalog.entries[catalog.lookup(&a.root).unwrap()];
    assert_eq!((entry.registered_at, entry.last_opened_at, entry.engine.as_ref(), entry.template),
        (13, Some(42), Some(&engine), Some(ProjectTemplate::Canvas2D)));
}

#[test]
fn hpin_04_recreated_root_keeps_one_record_and_relocation_inherits_pinning() {
    let fixture = Fixture::new();
    let a = fixture.project("A 中文", "旧名称");
    let target = fixture.project("B", "合并目标");
    fixture.register(&[&a, &target]);
    fixture.store.update(|catalog| {
        let index = catalog.lookup(&a.root).unwrap();
        catalog.entries[index].last_opened_at = Some(12);
        let index = catalog.lookup(&target.root).unwrap();
        catalog.entries[index].registered_at = 3;
        catalog.entries[index].last_opened_at = Some(8);
        Ok(())
    }).unwrap();
    let mut state = fixture.state();
    state.set_project_pinned(&a.root, true).unwrap();
    state.set_pinned_only(true).unwrap();
    finish_refresh(&mut state);
    let away = fixture.root.join(".away");
    fs::rename(&a.root, &away).unwrap();
    state.refresh();
    finish_refresh(&mut state);
    assert!(state.rows(true).next().unwrap().project.is_err());
    state.set_query("旧名称".into());
    assert_eq!(names(&state), ["旧名称"]);
    state.set_project_pinned(&a.root, false).unwrap();
    assert!(names(&state).is_empty());
    state.set_project_pinned(&a.root, true).unwrap();
    finish_refresh(&mut state);

    let rebuilt = fixture.project("A 中文", "重建名称");
    state.set_query(String::new());
    state.refresh();
    finish_refresh(&mut state);
    assert_eq!(names(&state), ["重建名称"]);
    assert_eq!(state.rows(true).next().unwrap().entry.last_opened_at, Some(12));
    assert!(state.snapshot.discovered.iter().all(|row| row.entry.root != rebuilt.root));
    let equivalent = me_project::cache_paths::to_display_path(&fixture.root).join("B").join("..").join("A 中文");
    for path in [&rebuilt.root, &rebuilt.root.join(PROJECT_FILE), &equivalent] {
        state.import_path(path).unwrap();
        assert!(state.notice.contains("already registered"));
    }
    let catalog = fixture.store.load().unwrap();
    assert_eq!(catalog.entries.len(), 2);
    let index = catalog.lookup(&rebuilt.root).unwrap();
    let registered = catalog.entries[index].registered_at;
    assert!(catalog.entries[index].pinned);

    let relocated = fixture.project("New location", "重新定位");
    let entry = fixture.store.relocate(&rebuilt.root, &relocated, false).unwrap();
    assert!(entry.pinned);
    assert_eq!((entry.root, entry.registered_at, entry.last_opened_at), (relocated.root.clone(), registered, Some(12)));
    let before = fs::read(fixture.store.path()).unwrap();
    assert_eq!(fixture.store.relocate(&relocated.root, &target, false).unwrap_err().code, "DuplicateProject");
    assert_eq!(fs::read(fixture.store.path()).unwrap(), before);
    let merged = fixture.store.relocate(&relocated.root, &target, true).unwrap();
    assert!(merged.pinned);
    assert_eq!((merged.root, merged.registered_at, merged.last_opened_at), (target.root.clone(), 3, Some(8)));
    state.refresh();
    finish_refresh(&mut state);
    assert_eq!(names(&state), ["合并目标"]);
    state.select(target.root.clone());
    state.open_prompt(Prompt::Remove);
    state.submit_prompt(false);
    finish_refresh(&mut state);
    assert!(fixture.store.load().unwrap().entries.is_empty());
    state.import_path(&target.root).unwrap();
    let catalog = fixture.store.load().unwrap();
    assert_eq!(catalog.entries.len(), 1);
    assert!(!catalog.entries[0].pinned);
    assert_eq!(catalog.entries[0].last_opened_at, None);
}

#[test]
fn hpin_05_concurrent_writes_lock_retry_root_focus_and_snapshot_isolation() {
    let fixture = Fixture::new();
    let a = fixture.project("A", "A");
    let b = fixture.project("B", "B");
    let c = fixture.project("C", "C");
    fixture.register(&[&a, &b, &c]);
    fixture.store.update(|catalog| {
        for entry in &mut catalog.entries { entry.registered_at = 1; }
        Ok(())
    }).unwrap();
    let mut state = fixture.state();
    state.select(b.root.clone());
    state.offset = 1;
    state.set_focus("ProjMenuPin_1");
    let stale = Snapshot::load(&fixture.store).unwrap();
    let old_generation = state.generation;
    let bytes = fs::read(fixture.store.path()).unwrap();
    let lock = fixture.store.lock().unwrap();
    assert_eq!(state.set_project_pinned(&b.root, true).unwrap_err().code, "StateBusy");
    assert!(state.notice.contains("StateBusy"));
    assert_eq!(names(&state), ["A", "B", "C"]);
    assert_eq!(state.focus, "ProjMenu_1");
    assert_eq!(state.selected.as_ref(), Some(&b.root));
    assert_eq!(fs::read(fixture.store.path()).unwrap(), bytes);
    drop(lock);
    state.set_project_pinned(&b.root, true).unwrap();
    assert_eq!(names(&state), ["B", "A", "C"]);
    assert_eq!(state.focus, "ProjMenu_0");
    assert_eq!(state.visible_rows().nth(state.offset).unwrap().1.entry.root, b.root);
    state.tx.send(Update::Refresh(old_generation, Box::new(Ok(stale)))).unwrap();
    finish_refresh(&mut state);
    assert_eq!(names(&state), ["B", "A", "C"]);

    let barrier = std::sync::Barrier::new(3);
    let mut right = fixture.state();
    let mut filter = fixture.state();
    thread::scope(|scope| {
        scope.spawn(|| { barrier.wait(); state.set_project_pinned(&a.root, true).unwrap(); });
        scope.spawn(|| { barrier.wait(); right.set_project_pinned(&c.root, true).unwrap(); });
        scope.spawn(|| { barrier.wait(); filter.set_pinned_only(true).unwrap(); });
    });
    let catalog = fixture.store.load().unwrap();
    assert!(catalog.pinned_only && catalog.entries.iter().all(|entry| entry.pinned));
    // Ready updates history from the latest catalog even when this process loaded an older snapshot.
    fixture.store.record_ready(&a).unwrap();
    let catalog = fixture.store.load().unwrap();
    assert!(catalog.pinned_only && catalog.entries.iter().all(|entry| entry.pinned));
    assert!(catalog.entries[catalog.lookup(&a.root).unwrap()].last_opened_at.is_some());

    state.refresh();
    finish_refresh(&mut state);
    let index = state.visible_index(&b.root).unwrap();
    state.set_focus(&format!("ProjMenuPin_{index}"));
    fixture.store.update(|catalog| {
        catalog.entries.retain(|entry| entry.root != b.root);
        Ok(())
    }).unwrap();
    assert_eq!(state.set_project_pinned(&b.root, false).unwrap_err().code, "ProjectNotRegistered");
    finish_refresh(&mut state);
    assert!(state.snapshot.catalog.lookup(&b.root).is_none());
    assert!(state.snapshot.catalog.entries.iter().all(|entry| entry.pinned));
    assert_eq!(state.focus, "HubPinnedOnly");
    assert!(state.selected.is_none());
}
