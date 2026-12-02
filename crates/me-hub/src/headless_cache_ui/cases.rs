use super::*;
use crate::cache_backend::{Action, Health, LockState};
use me_project::active_lock::{ActiveRole, SharedProjectLock};
use me_project::cache_journal::{CacheJournal, CacheTxMode, CacheTxStage};

const CACHE: &str = "Library/Cache/fixture.mcook";
const ORIGINAL: &[u8] = b"original derived cache bytes";

fn manage(replay: &mut Replay<'_>, root: &Path) -> Result {
    let i = replay.index(root)?;
    replay.click(&format!("ProjMenu_{i}"))?;
    let layout = replay.layout();
    let menu = node(&layout, "HubRowMenu")?.computed_rect;
    let list = node(&layout, "HubProjectList")?.computed_rect;
    check((menu.width - 420.0 * replay.dpi).abs() < 1.0 && list.contains(menu.x + menu.width, menu.y + menu.height), "row menu clipped")?;
    replay.click(&format!("ProjMenuCache_{i}"))?;
    replay.scanned(root)
}

pub(super) fn clean(replay: &mut Replay<'_>) -> Result {
    replay.size = [840, 600];
    let root = replay.project("保留布局", false)?;
    let cooked = format!("Library/Cache/ab/{}.mcook", "ab".repeat(32));
    let managed = [cooked.as_str(), "Library/Cache/sprite-atlas/page-00.mcook", "Library/Cache/fast_v4/t_1.bin", "Library/Cache/other.tmp"];
    for relative in managed { write(&root.join(relative), ORIGINAL)?; }
    write(&root.join("Library/EditorLayouts/custom.ron"), &[1; 120])?;
    write(&root.join("Library/Other/foreign"), &[2; 48])?;
    let before = fs::read(replay.state.store.path())?;
    manage(replay, &root)?;
    let report = replay.state.cache.report(&root).ok_or("missing scan report")?;
    check(report.categories.iter().all(|category| category.files == 1) && report.reclaimable_bytes == 4 * ORIGINAL.len() as u64, "cache category counts differ")?;
    check(replay.state.focus == "HubCacheCleanBtn", &format!("Manage Cache focused {}", replay.state.focus))?;
    check((report.layouts_bytes, report.unmanaged_bytes) == (120, 48), &format!("Protected totals: {} B and {} B", report.layouts_bytes, report.unmanaged_bytes))?;
    let tree = replay.layout();
    check(contains(&tree, "EditorLayouts 120 B") && contains(&tree, "Other Library 48 B"), "protected statistics text missing")?;
    replay.click("HubCacheCleanBtn")?;
    replay.capture("hcu-02-confirm", "HubCacheConfirmGoBtn")?;
    replay.key(NamedKey::Escape);
    check(replay.state.focus == "HubCacheCleanBtn" && replay.state.cache.confirm.is_none() && fs::read(root.join(&cooked))? == ORIGINAL, "Esc changed cache or lost focus")?;
    replay.confirm("HubCacheCleanBtn")?;
    replay.completed(&root, None)?;
    check(contains(&replay.layout(), "0 B · Empty") && !root.join(&cooked).exists(), "Clean did not reach empty cache")?;
    check(fs::read(root.join("Library/EditorLayouts/custom.ron"))? == [1; 120] && fs::read(root.join("Library/Other/foreign"))? == [2; 48], "protected bytes changed")?;
    check(fs::read(replay.state.store.path())? == before, "Clean changed project catalog")
}

pub(super) fn locked(replay: &mut Replay<'_>) -> Result {
    replay.size = [840, 600];
    let root = replay.project("锁冲突", false)?;
    let other = replay.project("独立工程", false)?;
    let cache = root.join(CACHE);
    write(&cache, ORIGINAL)?;
    let catalog = fs::read(replay.state.store.path())?;
    let lock = SharedProjectLock::acquire(&root, ActiveRole::Editor, "HCU-04")?;
    replay.select(&root)?;
    let current = replay.state.cache.report(&root).ok_or("missing lock report")?;
    check(current.lock == LockState::ActiveShared && current.holders.iter().any(|holder| holder.pid == std::process::id()), "active Editor lock or PID missing")?;
    check(!replay.state.cache_can(Action::Clean) && replay.layout().actionable(&format!("ProjQuick_{}", replay.index(&other)?)), "lock blocked another project or allowed Clean")?;
    replay.capture("hcu-04-active-lock", "HubCacheRetryBtn")?;
    drop(lock);
    replay.click("HubCacheRetryBtn")?;
    replay.wait(|state| state.cache_can(Action::Clean), "activity lock released")?;
    let sibling = root.join("Library/Cache/sibling.mcook");
    write(&sibling, b"sibling")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = fs::OpenOptions::new().read(true).share_mode(0x3).open(&cache)?;
        replay.confirm("HubCacheCleanBtn")?;
        replay.completed(&root, Some("CacheInUse"))?;
        check(contains(&replay.layout(), "0 Files Deleted") && fs::read(&cache)? == ORIGINAL && fs::read(&sibling)? == b"sibling", "handle conflict modified the clean set")?;
        drop(held);
        replay.click("HubCacheRetryBtn")?;
    }
    #[cfg(not(windows))]
    replay.confirm("HubCacheCleanBtn")?;
    replay.completed(&root, None)?;
    check(!cache.exists() && !sibling.exists() && fs::read(replay.state.store.path())? == catalog, "retry changed catalog or left live cache")
}

struct ReadOnly(PathBuf);

impl ReadOnly {
    fn set(path: PathBuf) -> Result<Self> {
        let mut permissions = fs::metadata(&path)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions)?;
        Ok(Self(path))
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::metadata(&self.0) {
            let mut permissions = metadata.permissions();
            #[cfg(windows)]
            permissions.set_readonly(false);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                permissions.set_mode(permissions.mode() | 0o200);
            }
            let _ = fs::set_permissions(&self.0, permissions);
        }
    }
}

pub(super) fn readonly(replay: &mut Replay<'_>) -> Result {
    replay.size = [840, 600];
    let root = replay.project("只读授权", false)?;
    let cache = root.join(CACHE);
    let source = root.join("assets/protected.txt");
    write(&source, b"protected")?;
    write(&cache, ORIGINAL)?;
    let _source_guard = ReadOnly::set(source.clone())?;
    let _cache_guard = ReadOnly::set(cache.clone())?;
    replay.select(&root)?;
    replay.confirm("HubCacheCleanBtn")?;
    replay.completed(&root, Some("ReadOnlyBlocked"))?;
    check(fs::read(&cache)? == ORIGINAL, "read-only failure changed cache")?;
    replay.capture("hcu-05-readonly", "HubCacheClearReadOnlyBtn")?;
    replay.click("HubCacheClearReadOnlyBtn")?;
    replay.completed(&root, None)?;
    check(!cache.exists() && fs::read(&source)? == b"protected" && fs::metadata(&source)?.permissions().readonly(), "read-only approval crossed cache boundary")
}

pub(super) fn reparse(replay: &mut Replay<'_>) -> Result {
    let root = replay.project("外部路径阻断", false)?;
    write(&root.join(CACHE), ORIGINAL)?;
    let target = replay.home.join("outside");
    write(&target.join("decoy.mcook"), b"decoy")?;
    let link = root.join("Library/Cache/sprite-atlas");
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("pwsh");
        install::hide_console(&mut command);
        let result = command.args(["-NoProfile", "-NonInteractive", "-Command",
            "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:MENGINE_HCU_LINK -Target $env:MENGINE_HCU_TARGET | Out-Null"])
            .env("MENGINE_HCU_LINK", crate::path_fmt::display_path(&link)).env("MENGINE_HCU_TARGET", crate::path_fmt::display_path(&target)).output()?;
        check(result.status.success(), &format!("Create fixture junction: {}", String::from_utf8_lossy(&result.stderr).trim()))?;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link)?;
    replay.select(&root)?;
    check(contains(&replay.layout(), "Unsafe Reparse Point Blocked") && !replay.state.cache_can(Action::Clean) && !replay.state.cache_can(Action::Rebuild), "reparse scan did not block both writes")?;
    #[cfg(windows)]
    check(contains(&replay.layout(), "JunctionOrMountPoint"), "junction type did not reach the diagnostic card")?;
    replay.capture("hcu-06-reparse", "HubCacheRescanBtn")?;
    #[cfg(windows)]
    fs::remove_dir(&link)?;
    #[cfg(unix)]
    fs::remove_file(&link)?;
    replay.click("HubCacheRescanBtn")?;
    replay.wait(|state| state.cache_can(Action::Clean), "reparse removed")?;
    check(fs::read(target.join("decoy.mcook"))? == b"decoy", "reparse scan touched decoy")
}

fn quarantine(root: &Path, stage: CacheTxStage, id: &str) -> Result<PathBuf> {
    let mut journal = CacheJournal::new(id.into(), CacheTxMode::Clean, true, false, None);
    let path = root.join(journal.quarantine_dir.as_deref().ok_or("no quarantine path")?);
    write(&path.join("fixture.mcook"), ORIGINAL)?;
    journal.transition(root, stage)?;
    Ok(path)
}

pub(super) fn recover(replay: &mut Replay<'_>) -> Result {
    replay.size = [840, 600];
    let root = replay.project("三种恢复状态", false)?;
    let first = quarantine(&root, CacheTxStage::Quarantined, &me_project::unique_id()?)?;
    let before = fs::read(replay.state.store.path())?;
    replay.select(&root)?;
    replay.capture("hcu-09-rollback", "HubCacheRollbackBtn")?;
    replay.click("HubCacheRollbackBtn")?;
    replay.completed(&root, None)?;
    check(!first.exists() && fs::read(root.join(CACHE))? == ORIGINAL, "rollback did not restore original bytes")?;
    replay.confirm("HubCacheCleanBtn")?;
    replay.completed(&root, None)?;
    let partial = quarantine(&root, CacheTxStage::CommittingPurge, &me_project::unique_id()?)?;
    replay.click("HubCacheRescanBtn")?;
    replay.scanned(&root)?;
    check(!replay.layout().focus.iter().any(|id| id == "HubCacheRollbackBtn"), "partial purge exposed rollback")?;
    replay.click("HubCachePurgeBtn")?;
    replay.completed(&root, None)?;
    check(!partial.exists() && !root.join(CACHE).exists(), "partial purge left residue")?;
    let orphan = quarantine(&root, CacheTxStage::Quarantined, &me_project::unique_id()?)?;
    write(&root.join(CACHE), b"new live cache")?;
    replay.click("HubCacheRescanBtn")?;
    replay.scanned(&root)?;
    check(contains(&replay.layout(), "Orphan Residue") && replay.state.cache_can(Action::Clean), "orphan blocked live-cache controls")?;
    replay.click("HubCachePurgeBtn")?;
    replay.completed(&root, None)?;
    check(!orphan.exists() && fs::read(root.join(CACHE))? == b"new live cache" && fs::read(replay.state.store.path())? == before, "orphan purge modified live cache or catalog")
}

pub(super) fn layout(replay: &mut Replay<'_>) -> Result {
    let root = replay.project("路径 中有空格", false)?;
    replay.project("可切换工程", false)?;
    quarantine(&root, CacheTxStage::Quarantined, &me_project::unique_id()?)?;
    let mut failure: Failure = ProjectError::new("SceneLoadFailed", "Startup scene needs repair").into();
    failure.attempt_dir = Some(replay.home.join("startup-logs"));
    replay.state.diagnostics.insert(root.clone(), failure);
    replay.size = [640, 480];
    replay.state.detail = false;
    manage(replay, &root)?;
    check(replay.state.detail && replay.state.focus == "HubCacheRollbackBtn", "menu did not expand the drawer or focus recovery")?;
    let required = ["HubCacheRollbackBtn", "HubCachePurgeBtn", "HubRevealBtn", "HubRemoveRecordBtn"];
    for (size, dpi) in [([640, 480], 1.0), ([680, 560], 1.0), ([840, 600], 1.0), ([1260, 900], 1.5)] {
        replay.size = size;
        replay.dpi = dpi;
        replay.state.detail_offset = 0;
        let first = replay.layout();
        let scroll = first.detail_scroll.as_ref().ok_or("missing detail scroll")?;
        check(scroll.max_offset > 0 && !first.actionable("HubRemoveRecordBtn"), "offscreen action leaked into hit targets")?;
        let thumb = node(&first, "HubProjectDetailsScroll::thumb")?;
        check(thumb.style.width == Some(3.0 * dpi) && (thumb.computed_rect.width - 3.0 * dpi).abs() <= 0.5 && thumb.style.corner_radius == 0.0,
            &format!("scrollbar width or radius at {size:?} @ {dpi}: {} px", thumb.computed_rect.width))?;
        let detail = node(&first, "HubProjectDetails")?.computed_rect;
        check(first.detail_contains(detail.x + 10.0 * dpi, detail.y + 10.0 * dpi), "physical cursor did not route to detail scroll")?;
        for _ in 0..scroll.max_offset { let tree = replay.layout(); input::scroll(&mut replay.state, &tree, true, true); }
        let end = replay.layout();
        let clip = node(&end, "HubProjectDetailsScroll")?.computed_rect;
        for id in &required[2..] {
            let rect = node(&end, id)?.computed_rect;
            check(hit(&end, id)? && rect.y + rect.height <= clip.y + clip.height - 4.0 * dpi, "bottom tool was clipped")?;
        }
        replay.state.detail_offset = 0;
        replay.state.set_focus("Nav_Projects");
        let order = replay.layout().focus;
        check(order.ends_with(&["HubMinimize".into(), "HubMaximize".into(), "HubClose".into()]), "window controls left the end of focus ring")?;
        let mut seen = Vec::new();
        for _ in 0..order.len() {
            replay.key(NamedKey::Tab);
            let id = replay.state.focus.as_str();
            if required.contains(&id) {
                check(hit(&replay.layout(), id)?, "Tab left a clipped cache action")?;
                seen.push(id.to_owned());
            }
        }
        check(seen == required, "incomplete Tab ring")?;
        replay.capture(&format!("hcu-10-{}x{}", size[0], size[1]), "HubCacheRollbackBtn")?;
    }
    check(replay.state.cache.report(&root).is_some_and(|r| r.health == Health::QuarantineResidue), "layout replay changed cache health")
}
