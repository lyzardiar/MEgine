use super::{check, io, node, verify_error, wait};
use crate::{catalog::Store, input, install::Install, path_fmt::{display_path, text_width}, shell::{self, Layout},
    state::{Effect, Modal, Page, Prompt, State, Verified, offline::{Backend, Event, Failure, Outcome, Phase, Preview, PreviewResult, Report, Status}}};
use me_project::{EngineManifest, ProjectError, Result, Role, SCHEMA_VERSION};
use me_ui::WidgetKind;
use serde::Serialize;
use std::{fs, path::Path, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}}, thread, time::{Duration, Instant}};
use winit::keyboard::{Key, ModifiersState, NamedKey};

const SIZE: [u32; 2] = [1120, 720];
const NARROW: [u32; 2] = [200, 900];

#[cfg(test)]
#[path = "headless_offline/online.rs"]
mod online;

#[derive(Serialize)]
struct Evidence {
    schema_version: u32,
    package: String,
    engine_version: String,
    builds: [String; 2],
    registered_cards: bool,
    real_preview: bool,
    wrapped_lines_at_200_px: usize,
    checks: Vec<&'static str>,
}

pub fn verify_offline(store: Store, package: &Path, output: &Path) -> Result<()> {
    let state = State::new(store, true);
    let backend = state.offline.backend.clone();
    let package = io(package, package.canonicalize())?;
    let preview = backend.preview(&state.store, &package).map_err(|failure| failure.error)?;
    let evidence = exercise(state, preview, Some(backend))?;
    let path = write_evidence(&evidence, output)?;
    println!("Hub offline UI verified: {} checks at {}", evidence.checks.len(), path.display());
    Ok(())
}

fn write_evidence(evidence: &Evidence, output: &Path) -> Result<std::path::PathBuf> {
    io(output, fs::create_dir_all(output))?;
    let path = output.join("hub-offline-ui.ron");
    let text = ron::ser::to_string_pretty(evidence, ron::ser::PrettyConfig::default()).map_err(|err| verify_error(err.to_string()))?;
    io(&path, fs::write(&path, text))?;
    Ok(path)
}

fn exercise(mut state: State, preview: Preview, real_preview: Option<Arc<dyn Backend>>) -> Result<Evidence> {
    let using_real_preview = real_preview.is_some();
    if using_real_preview {
        let roots = state.store.load()?.engines;
        wait(&mut state, |state| state.snapshot.catalog.engines == roots, "registered engine snapshot")?;
    }
    let script = Arc::new(Script { preview: preview.clone(), real_preview, attempts: AtomicUsize::new(0), roles_done: AtomicBool::new(false), release: AtomicBool::new(false) });
    state.offline.backend = script.clone();

    click(&mut state, "Nav_Installs")?;
    focus(&mut state, "HubImportOfflinePackage")?;
    check(node(&layout(&state, SIZE), "HubImportOfflinePackage")?.style.border_color == shell::FOCUS_PINK, "import focus ring missing")?;
    press(&mut state, NamedKey::Enter);
    check(matches!(state.modal, Some(Modal::Path { kind: Prompt::OfflinePackage, .. })) && state.focus == "HubPathInput", "keyboard import did not open package prompt")?;
    check(matches!(click(&mut state, "HubPathBrowse")?, Some(Effect::BrowseOfflinePackage)), "package prompt did not request the package picker")?;
    click(&mut state, "HubPathInput")?;
    state.edit_text(Some(&preview.package.to_string_lossy()));
    press(&mut state, NamedKey::Enter);
    wait(&mut state, reviewed, "offline package preview")?;
    check(script.attempts.load(Ordering::Acquire) == 0 && state.focus == "HubOfflineDismiss", "preview ran installation or focused destructive confirmation")?;
    let normal = layout(&state, SIZE);
    check(label(&normal, "HubOfflineIdentity")?.contains(&preview.build_id) && label(&normal, "HubOfflineIdentity")?.contains(&preview.engine_version)
        && label(&normal, "HubOfflineIdentity")?.contains(&format!("{}-{}", preview.host_os, preview.host_arch)), "preview identity missing")?;
    let roles = label(&normal, "HubOfflineRoles")?;
    check(roles.contains("Editor") && roles.contains("CLI") && roles.contains("Player") == preview.roles.contains(&Role::Player), "preview roles do not match the package")?;
    check_path(&normal, "HubOfflineFile", &preview.package)?;
    check_path(&normal, "HubOfflineDestination", &preview.destination)?;
    let narrow = layout(&state, NARROW);
    let wrapped = narrow.tree.iter().filter(|(_, node)| node.name.starts_with("HubOfflineDestination::line_")).count() + 1;
    check(wrapped > 1 && narrow.actionable("HubOfflineInstall") && narrow.actionable("HubOfflineDismiss"), "200 px preview path or actions did not fit")?;
    for (_, line) in narrow.tree.iter().filter(|(_, node)| node.name.starts_with("HubOfflineDestination")) {
        if let WidgetKind::Label { text, font_size } = &line.kind {
            check(text_width(text, *font_size) <= line.computed_rect.width - 7.0, "wrapped path line exceeds the 200 px panel")?;
        }
    }

    focus(&mut state, "HubOfflineInstall")?;
    press(&mut state, NamedKey::Enter);
    wait(&mut state, |state| matches!(&state.offline.status, Status::Running(job) if job.bytes == Some((32, 128))), "byte progress")?;
    let progress = layout(&state, SIZE);
    let track = node(&progress, "HubOfflineProgress")?.computed_rect.width;
    let fill = node(&progress, "HubOfflineProgressFill")?.computed_rect.width;
    check(label(&progress, "HubOfflineBytes")? == "32 B / 128 B" && (fill - track * 0.25).abs() < 1.0, "byte count and progress width disagree")?;
    check(progress.actionable("HubOfflineCancel") && state.focus == "HubOfflineCancel", "extraction cancel is inaccessible")?;
    press(&mut state, NamedKey::Space);
    wait(&mut state, |state| matches!(&state.offline.status, Status::Done(Ok(Outcome::Cancelled))), "cancellation")?;

    retry(&mut state)?;
    wait(&mut state, |state| matches!(&state.offline.status, Status::Done(Err(failure)) if failure.error.code == "EnginePackageIntegrityMismatch"), "integrity failure")?;
    let failed = layout(&state, SIZE);
    check(label(&failed, "HubOfflineError")?.contains("EnginePackageIntegrityMismatch")
        && label(&failed, "HubOfflineErrorPath")?.contains("editor.exe")
        && label(&failed, "HubOfflineFailedPhase")? == Phase::Extracting.label(), "failure code, phase or associated path missing")?;

    retry(&mut state)?;
    wait(&mut state, |state| state.offline.recovery_required, "recovery required")?;
    let blocked = layout(&state, SIZE);
    check(!blocked.actionable("HubImportOfflinePackage") && !blocked.actionable("HubOfflineRetry") && blocked.actionable("HubOfflineRecover"), "recovery requirement did not gate import")?;
    focus(&mut state, "HubOfflineRecover")?;
    press(&mut state, NamedKey::Enter);
    wait(&mut state, |state| matches!(&state.offline.status, Status::Done(Ok(Outcome::Recovered(_)))), "recovery complete")?;
    check(label(&layout(&state, SIZE), "HubOfflineRecovery")?.contains("staging"), "recovery result missing")?;

    retry(&mut state)?;
    let role_check = wait(&mut state, |state| matches!(&state.offline.status, Status::Running(job) if job.bytes == Some((128, 128))), "role verification")
        .and_then(|()| check(label(&layout(&state, SIZE), "HubOfflinePhase")? == "Verifying engine roles", "role verification phase missing"));
    script.roles_done.store(true, Ordering::Release);
    role_check?;
    let publishing = wait(&mut state, |state| matches!(&state.offline.status, Status::Running(job) if job.phase == Phase::Publishing), "short commit section");
    let result = publishing.and_then(|()| check_publishing(&mut state, &preview));
    script.release.store(true, Ordering::Release);
    let (builds, registered_cards) = result?;
    wait(&mut state, |state| matches!(&state.offline.status, Status::Done(Ok(Outcome::Installed { .. }))), "installation completion")?;
    check(label(&layout(&state, SIZE), "HubOfflinePhase")? == "Installed", "installed result missing")?;
    Ok(Evidence { schema_version: 1, package: display_path(&preview.package), engine_version: preview.engine_version, builds, registered_cards, real_preview: using_real_preview,
        wrapped_lines_at_200_px: wrapped, checks: vec!["keyboard import and picker route", "explicit preview confirmation", "identity and declared roles",
            "200 px path wrapping", "byte progress and cancellation", "failure phase and associated path", "recovery and explicit retry", "role verification phase",
            "publishing cancel gate and browsing", "same-version distinct build cards"] })
}

fn check_publishing(state: &mut State, preview: &Preview) -> Result<([String; 2], bool)> {
    let page = layout(state, SIZE);
    check(label(&page, "HubOfflinePhase")?.starts_with("Publishing") && !page.actionable("HubOfflineCancel") && !page.focus.iter().any(|id| id == "HubOfflineCancel"), "commit section exposes Cancel")?;
    input::activate(state, "HubOfflineCancel");
    press(state, NamedKey::Escape);
    check(matches!(&state.offline.status, Status::Running(job) if !job.cancel.load(Ordering::Acquire)), "late Cancel reached the worker")?;
    click(state, "Nav_Projects")?;
    check(state.page == Page::Projects, "commit section blocked navigation")?;
    click(state, "Nav_Installs")?;
    let mut pair = state.snapshot.installs.iter().enumerate().filter_map(|(index, item)| {
        let install = item.install.as_ref().ok()?;
        (state.snapshot.catalog.engines.contains(&item.root) && install.manifest.engine_version == preview.engine_version
            && crate::install::ROLES.iter().zip(&item.roles).all(|(&role, check)| install.manifest.executable(role).is_none() || check.is_ok()))
            .then_some((index, install.manifest.build_id.clone()))
    });
    let real = pair.next().and_then(|a| pair.find(|(_, build)| build != &a.1).map(|b| (a, b)));
    let ((a, left), (b, right), registered) = if let Some((a, b)) = real { (a, b, true) } else {
        // The fixed two-build run supplies registered cards. A single input can also check layout with two synthetic view records.
        let peer = format!("{}-peer", preview.build_id);
        state.snapshot.installs = vec![card(preview, &preview.build_id), card(preview, &peer)];
        ((0, preview.build_id.clone()), (1, peer), false)
    };
    state.offset = a;
    let page = layout(state, SIZE);
    check(label(&page, &format!("HubInstall_{a}::build"))?.contains(&left), "first registered build card missing during commit")?;
    state.offset = b;
    let page = layout(state, SIZE);
    check(label(&page, &format!("HubInstall_{b}::build"))?.contains(&right), "second registered build card missing during commit")?;
    Ok(([left, right], registered))
}

fn card(preview: &Preview, build: &str) -> Verified {
    let root = preview.destination.join(build);
    let manifest = EngineManifest { schema_version: SCHEMA_VERSION, engine_version: preview.engine_version.clone(), build_id: build.into(), host_os: preview.host_os.clone(),
        host_arch: preview.host_arch.clone(), editor: "editor.exe".into(), cli: "cli.exe".into(), player: preview.roles.contains(&Role::Player).then(|| "player.exe".into()) };
    let roles = crate::install::ROLES.iter().map(|&role| manifest.executable(role).map(Path::to_owned).ok_or_else(|| ProjectError::new("EngineUnavailable", "role not declared"))).collect();
    Verified { root: root.clone(), install: Ok(Install { root, manifest }), roles }
}

fn reviewed(state: &State) -> bool { matches!(&state.offline.status, Status::Review(_)) }
fn layout(state: &State, size: [u32; 2]) -> Layout { shell::build(state, size, 1.0, None) }

fn label<'a>(page: &'a Layout, id: &str) -> Result<&'a str> {
    match &node(page, id)?.kind { WidgetKind::Label { text, .. } => Ok(text), _ => Err(verify_error(format!("{id} is not a label"))) }
}

fn check_path(page: &Layout, id: &str, path: &Path) -> Result<()> {
    let mut lines = label(page, id)?.to_owned();
    for index in 1..4 {
        let Ok(line) = label(page, &format!("{id}::line_{index}")) else { break; };
        lines.push_str(line);
    }
    let compact = |value: &str| value.chars().filter(|ch| !ch.is_whitespace()).collect::<String>();
    check(compact(&lines) == compact(&display_path(path)), &format!("{id} rendered the wrong path: {lines}"))
}

fn press(state: &mut State, key: NamedKey) {
    let page = layout(state, SIZE);
    input::key(state, &page, &Key::Named(key), ModifiersState::empty(), None);
}

fn focus(state: &mut State, id: &str) -> Result<()> {
    for _ in 0..layout(state, SIZE).focus.len() {
        if state.focus == id { return Ok(()); }
        press(state, NamedKey::Tab);
    }
    check(state.focus == id, &format!("Tab does not reach {id}"))
}

fn click(state: &mut State, id: &str) -> Result<Option<Effect>> {
    let page = layout(state, SIZE);
    let rect = node(&page, id)?.computed_rect;
    check(page.hit(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5).as_deref() == Some(id), &format!("{id} not hittable"))?;
    Ok(input::activate(state, id))
}

fn retry(state: &mut State) -> Result<()> {
    click(state, "HubOfflineRetry")?;
    wait(state, reviewed, "retry preview")?;
    click(state, "HubOfflineInstall")?;
    Ok(())
}

struct Script {
    preview: Preview,
    real_preview: Option<Arc<dyn Backend>>,
    attempts: AtomicUsize,
    roles_done: AtomicBool,
    release: AtomicBool,
}

impl Backend for Script {
    fn preview(&self, store: &Store, path: &Path) -> PreviewResult {
        if let Some(backend) = &self.real_preview { return backend.preview(store, path); }
        if path == self.preview.package { return Ok(self.preview.clone()); }
        Err(Failure::new(ProjectError::at("EnginePackageMissing", path, "test package not found"), Some(path.to_owned())))
    }

    fn import(&self, _store: &Store, confirmed: &Preview, cancel: &AtomicBool, publish: &mut dyn FnMut(Event)) -> Report {
        if confirmed.fingerprint != self.preview.fingerprint { return Err(Failure::new(verify_error("package changed after preview"), Some(confirmed.package.clone()))); }
        let failure = |code: &str, path: &Path| Failure::new(ProjectError::at(code, path, "offline UI verification fixture"), Some(path.to_owned()));
        match self.attempts.fetch_add(1, Ordering::AcqRel) {
            0 => {
                publish(Event::Bytes { done: 32, total: 128 });
                wait_flag(cancel).then_some(Outcome::Cancelled).ok_or_else(|| failure("UiVerificationFailed", &confirmed.package))
            }
            1 => Err(failure("EnginePackageIntegrityMismatch", Path::new("payload/editor.exe"))),
            2 => {
                publish(Event::Phase { phase: Phase::Publishing, cancellable: false });
                Err(failure("EngineInstallRecoveryRequired", &confirmed.destination))
            }
            _ => {
                publish(Event::Bytes { done: 128, total: 128 });
                if !wait_flag(&self.roles_done) { return Err(failure("UiVerificationFailed", &confirmed.destination)); }
                publish(Event::Phase { phase: Phase::Verified, cancellable: true });
                publish(Event::Phase { phase: Phase::Publishing, cancellable: false });
                if !wait_flag(&self.release) { return Err(failure("UiVerificationFailed", &confirmed.destination)); }
                publish(Event::Phase { phase: Phase::Registered, cancellable: false });
                Ok(Outcome::Installed { recovery: None })
            }
        }
    }

    fn recover(&self, _store: &Store) -> Report { Ok(Outcome::Recovered("Cleaned interrupted staging directory".into())) }
}

fn wait_flag(flag: &AtomicBool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !flag.load(Ordering::Acquire) && Instant::now() < deadline { thread::sleep(Duration::from_millis(5)); }
    flag.load(Ordering::Acquire)
}

#[cfg(test)]
#[test]
fn offline_installs_ui_routes_and_headless_states() {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_9af8b646");
    let store = Store::new(parent.join(format!("unused-state-{}", std::process::id())));
    let state = State::new(store, true);
    let preview = Preview { package: parent.join("offline-packages/installation-a.me-engine.zip"), destination: parent.join("state/engines/0123456789abcdef0123456789abcdef0123456789abcdef"),
        engine_version: "2.0.0-alpha.0".into(), build_id: "build-a".into(), host_os: "windows".into(), host_arch: "x86_64".into(), roles: vec![Role::Editor, Role::Cli, Role::Player], fingerprint: "fixture".into() };
    let evidence = exercise(state, preview, None).unwrap();
    assert_eq!(evidence.checks.len(), 10);
    assert!(!evidence.real_preview && !evidence.registered_cards);
    write_evidence(&evidence, &parent.join("synthetic")).unwrap();
}
