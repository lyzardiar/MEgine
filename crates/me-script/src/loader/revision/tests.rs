use super::*;
use crate::{QuickJsVm, watcher::ScriptRevisionWatcher};
use me_asset::ImporterKind;
use std::{sync::atomic::{AtomicU64, Ordering}, time::Instant};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_513d2503").join(name);
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn write(&self, path: &str, contents: &str) { fs::write(self.0.join(path), contents).unwrap(); }

    fn capture(&self, entries: &[ScriptReloadEntry], global: Option<&str>, active: &ScriptDependencyGraph) -> ScriptSourceSnapshot {
        ScriptSourceSnapshot::capture(&self.0, entries, global, active).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let root = self.0.canonicalize().unwrap();
        assert_eq!(root.parent(), Some(self.0.parent().unwrap().canonicalize().unwrap().as_path()));
        fs::remove_dir_all(root).unwrap();
    }
}

fn entry(path: &str) -> ScriptReloadEntry { ScriptReloadEntry::new(None, path) }

#[test]
fn source_revision_requires_two_identical_reads_at_least_50_ms_apart() {
    let project = Project::new();
    let path = "assets/A.js";
    project.write(path, "export default { value: 1 };");
    let initial = ScriptSourceSnapshot::discover(
        &project.0.canonicalize().unwrap(), &BTreeSet::from([entry(path)]), None, &ScriptDependencyGraph::default(),
    ).unwrap();
    let mut reads = 1;
    let mut last_read = Instant::now();
    let snapshot = initial.confirm(|revision| {
        assert!(last_read.elapsed() >= Duration::from_millis(50));
        reads += 1;
        if reads == 2 { project.write(path, "export default { value: 2 };"); }
        last_read = Instant::now();
        revision.reread()
    }).unwrap();
    assert_eq!(reads, 3);
    assert!(snapshot.load(None, path).unwrap().executable_js.contains("value: 2"));
}

#[test]
fn source_revision_caps_missing_and_unstable_reads_at_six_retries() {
    let project = Project::new();
    let path = "assets/A.js";
    let root = project.0.canonicalize().unwrap();
    let active = ScriptDependencyGraph::default();
    let entries = BTreeSet::from([entry(path)]);
    let mut tries = 0;
    let missing = ScriptSourceSnapshot::discover(&root, &entries, None, &active).unwrap()
        .confirm(|revision| { tries += 1; revision.reread() }).unwrap();
    assert_eq!(tries, 6);
    assert!(missing.entry_fault(&entry(path)).unwrap().message.contains("missing"));
    project.write(path, "export default { value: 0 };");
    let mut tries = 0;
    let unstable = ScriptSourceSnapshot::discover(&root, &entries, None, &active).unwrap()
        .confirm(|revision| {
            tries += 1;
            project.write(path, &format!("export default {{ value: {tries} }};"));
            revision.reread()
        }).unwrap_err();
    assert_eq!(tries, 6);
    assert!(unstable.to_string().contains("did not stabilize after 6 retries"));
}

#[test]
fn source_revision_dedupes_same_content_and_failure_but_allows_retry() {
    let project = Project::new();
    let path = "assets/A.js";
    let active = ScriptDependencyGraph::default();
    let entries = [entry(path)];
    let mut watcher = ScriptRevisionWatcher::new(project.0.clone());
    project.write(path, "export default {};");
    let initial = watcher.poll(&entries, None, &active, false).unwrap().unwrap();
    project.write(path, "export default {};");
    assert!(watcher.poll(&entries, None, &active, false).unwrap().is_none());
    project.write(path, "export default {");
    let broken = watcher.poll(&entries, None, &active, false).unwrap().unwrap();
    assert!(broken.entry_fault(&entries[0]).is_some());
    let group = broken.affected_groups(&initial).pop().unwrap();
    let fingerprint = broken.group_fingerprint(&group);
    assert!(watcher.should_report_failure(fingerprint, false));
    assert!(!watcher.should_report_failure(fingerprint, false));
    let explicit = watcher.poll(&entries, None, &active, true).unwrap().unwrap();
    assert_eq!(fingerprint, explicit.group_fingerprint(&group));
    assert!(watcher.should_report_failure(fingerprint, true));
    project.write(path, "export default { broken: ");
    let new = watcher.poll(&entries, None, &active, false).unwrap().unwrap();
    assert!(watcher.should_report_failure(new.group_fingerprint(&group), false));
}

#[test]
fn source_revision_reports_original_import_syntax_faults_per_entry() {
    let project = Project::new();
    let a = entry("assets/A.js");
    let b = entry("assets/B.ts");
    let unrelated = entry("assets/U.js");
    project.write("assets/A.js", "import { value } from './Shared.ts'; export default { value };");
    project.write("assets/B.ts", "import { value } from './Shared.ts'; export default { value };");
    project.write("assets/U.js", "export default {};");
    project.write("assets/Shared.ts", "export const revision: number = 3;\nexport const value: = ;\n");
    let snapshot = project.capture(&[a.clone(), b.clone(), unrelated.clone()], None, &ScriptDependencyGraph::default());
    for entry in [&a, &b] {
        let fault = snapshot.entry_fault(entry).unwrap();
        assert!(matches!(fault.kind, ScriptFaultKind::TsUnsupportedSyntax { .. }));
        let loc = fault.location.as_ref().unwrap();
        assert_eq!((&*fault.script_path, &*loc.script_path, loc.line), ("assets/Shared.ts", "assets/Shared.ts", 2));
        assert!(loc.col > 0);
    }
    assert!(snapshot.entry_fault(&unrelated).is_none());

    project.write("assets/A.js", "import { value } from './Shared.js'; export default { value };");
    project.write("assets/Shared.js", "export const revision = 3;\nexport const value = ;\n");
    let snapshot = project.capture(&[a.clone(), unrelated.clone()], None, &ScriptDependencyGraph::default());
    let fault = snapshot.entry_fault(&a).unwrap();
    let loc = fault.location.as_ref().unwrap();
    assert_eq!((fault.kind.clone(), &*fault.script_path, &*loc.script_path, loc.line), (ScriptFaultKind::SyntaxError, "assets/Shared.js", "assets/Shared.js", 2));
    assert!(loc.col > 0);
    assert!(snapshot.entry_fault(&unrelated).is_none());
}

#[test]
fn source_revision_install_reuses_only_the_same_typescript_and_keeps_native_columns() {
    let project = Project::new();
    let root = "assets/Main.js";
    let dependency = "assets/Step.ts";
    project.write(root, "import { step } from './Step.ts'; export default { step };");
    project.write(dependency, "const note: string = '界'; export const step: number = 123;");
    let snapshot = project.capture(&[entry(root)], None, &ScriptDependencyGraph::default());
    let loader = crate::CachedTsTranspileLoader::new(&project.0).unwrap();
    let cache = project.0.join("Library/Cache/scripts");
    loader.begin_install(&snapshot);
    let initial_map = loader.source_map(dependency).unwrap();
    let loaded = loader.load(None, dependency).unwrap();
    assert!(Arc::ptr_eq(&loader.source_map(dependency).unwrap(), &initial_map));
    let column = loaded.executable_js.find("123").unwrap() as u32 + 1;
    assert_eq!(loader.map_frame(dependency, 1, column), loaded.map_quickjs_location(1, column));
    assert!(loader.map_frame(dependency, 1, column).col > 0);
    assert!(!cache.exists());

    project.write(dependency, "export const step: number = 456;");
    assert!(loader.load(None, dependency).unwrap().executable_js.contains("456"));
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 2);
    assert!(!Arc::ptr_eq(&loader.source_map(dependency).unwrap(), &initial_map));
    project.write(dependency, "const note: string = '界'; export const step: number = 123;");
    loader.begin_install(&snapshot);
    loader.end_install();
    assert_eq!(loader.load(None, dependency).unwrap().content_blake3, loaded.content_blake3);
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 4);
}

#[test]
fn source_revision_freezes_new_dependencies_and_records_real_quickjs_edges() {
    let project = Project::new();
    let a = "assets/A.js";
    let b = "assets/B.mjs";
    let u = "assets/U.js";
    let shared = "assets/Shared.js";
    let new = "New.ts";
    project.write(a, "import { value } from './Shared.js'; export default { value };");
    project.write(b, "import { value } from './Shared.js'; export default { value };");
    project.write(u, "export default {};");
    project.write(shared, "export const value = 10;");
    let entries = [entry(a), entry(b), entry(u)];
    let before = project.capture(&entries, None, &ScriptDependencyGraph::default());
    assert_eq!(before.dependency_graph().edges().count(), 2);

    project.write(a, "import { value } from '../New.ts'; export default { value };");
    let new_source = "import type {Thing} from './EditorOnly.ts'; export const value: number = 20;";
    project.write(new, new_source);
    let candidate = Arc::new(project.capture(&entries, None, before.dependency_graph()));
    assert_eq!(candidate.dependency_graph().edges().map(|edge| (edge.importer.as_str(), edge.target())).collect::<Vec<_>>(), [(a, new), (b, shared)]);
    let groups = candidate.affected_groups(&before);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].entries, BTreeSet::from([entry(a), entry(b)]));
    assert!(!groups[0].stop_then_play);
    assert!(candidate.is_current(before.dependency_graph()));

    project.write(new, "throw new Error('must not evaluate live bytes');");
    let frozen = candidate.load(None, new).unwrap();
    assert!(frozen.source_map().unwrap().is_some());
    assert_eq!(frozen.content_blake3, *blake3::hash(new_source.as_bytes()).as_bytes());
    assert!(!project.0.join("Library").exists());
    assert!(!candidate.is_current(before.dependency_graph()));
    assert!(candidate.load(None, "EditorOnly.ts").unwrap_err().to_string().contains("outside the frozen revision"));
    let mut vm = QuickJsVm::with_memory_limit(16 * 1024 * 1024).unwrap();
    vm.configure_loader(candidate.clone());
    let (behavior, _) = vm.load_behavior(candidate.load(None, a).unwrap());
    assert!(behavior.is_ok());
    assert!(vm.dependency_graph().edges().any(|edge| edge.importer == a && edge.target() == new));

    project.write(new, "export const value: number = 30;");
    project.write(b, "import { value } from '../New.ts'; export default { value };");
    let joined = project.capture(&entries, None, candidate.dependency_graph());
    let groups = joined.affected_groups(&candidate);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].entries, BTreeSet::from([entry(a), entry(b)]));
}

#[test]
fn source_revision_guid_move_and_sidecar_bytes_are_revalidated() {
    let project = Project::new();
    let old = "assets/Before.ts";
    let moved = "assets/After.ts";
    project.write(old, "export default {};");
    let meta = AssetMeta::load_or_create(&project.0.join(old), old, ImporterKind::Script).unwrap();
    let entries = [ScriptReloadEntry::new(Some(meta.guid), old)];
    let active = ScriptDependencyGraph::default();
    let before = project.capture(&entries, None, &active);
    fs::rename(project.0.join(old), project.0.join(moved)).unwrap();
    let moved_meta = AssetMeta::sidecar_path(&project.0.join(moved));
    fs::rename(AssetMeta::sidecar_path(&project.0.join(old)), &moved_meta).unwrap();
    assert!(!before.is_current(&active));
    assert_eq!(before.load(Some(meta.guid), moved).unwrap().module_specifier, old);

    let after = project.capture(&entries, None, &active);
    assert_eq!(after.load(Some(meta.guid), old).unwrap().module_specifier, moved);
    let groups = after.affected_groups(&before);
    assert_eq!(groups[0].entries, entries.into_iter().collect());
    assert_eq!(groups[0].modules, BTreeSet::from([old.into(), moved.into()]));
    let mut bytes = fs::read(&moved_meta).unwrap();
    bytes.push(b'\n');
    fs::write(&moved_meta, &bytes).unwrap();
    assert!(!after.is_current(&active));
    let edited = project.capture(&[entry(moved)], None, &active);
    assert_eq!(edited.load(None, moved).unwrap().content_blake3, after.load(Some(meta.guid), old).unwrap().content_blake3);
}

#[test]
fn source_revision_global_group_preserves_independent_group_and_checks_live_graph() {
    let project = Project::new();
    let a = "assets/A.js";
    let b = "assets/B.js";
    let u = "assets/U.js";
    let global = "assets/Global.js";
    let shared = "assets/Shared.js";
    for path in [a, b] { project.write(path, "import './Shared.js'; export default {};"); }
    for path in [u, shared, global] { project.write(path, "export default {};"); }
    let entries = [entry(a), entry(b), entry(u)];
    let mut live = ScriptDependencyGraph::default();
    live.record(global, shared, Some(shared));
    let before = project.capture(&entries, Some(global), &live);
    project.write(shared, "export const changed = 1;");
    project.write(u, "export default { changed: true };");
    let candidate = project.capture(&entries, Some(global), &live);
    let groups = candidate.affected_groups(&before);
    assert_eq!(groups.len(), 2);
    assert!(groups.iter().any(|group| group.stop_then_play && group.entries == BTreeSet::from([entry(a), entry(b)])));
    assert!(groups.iter().any(|group| !group.stop_then_play && group.entries == BTreeSet::from([entry(u)])));
    assert!(candidate.is_current(&live));
    live.record(global, u, Some(u));
    assert!(!candidate.is_current(&live));
}

#[test]
fn source_revision_reports_dynamic_and_missing_dependencies_per_entry() {
    let project = Project::new();
    let a = "assets/A.js";
    let b = "assets/B.js";
    let u = "assets/U.js";
    project.write(a, "import './Missing.js'; export default {};");
    project.write(b, "export default { start() { return import('./Missing.js'); } };");
    project.write(u, "export default { message: \"import('./Missing.js')\" };");
    let active = ScriptDependencyGraph::default();
    let candidate = project.capture(&[entry(a), entry(b), entry(u)], None, &active);
    assert!(candidate.entry_fault(&entry(a)).unwrap().message.contains("script file is missing"));
    assert!(candidate.preflight(None, a).is_err());
    assert!(candidate.entry_fault(&entry(b)).unwrap().message.contains("dynamic import"));
    assert!(candidate.entry_fault(&entry(u)).is_none());
    assert!(!candidate.permits_import(u, "assets/Missing.js"));
    project.write("assets/Missing.js", "export default {};");
    assert!(!candidate.is_current(&active));
}
