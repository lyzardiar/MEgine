use super::*;
use crate::cache_backend::{Action, Health, Phase};

const OLD: &str = "Library/Cache/fast_v4/t_warm.bin";
const PNG: &[u8] = include_bytes!("../../../../assets/tilemap-grid/Textures/Green.png");
const META: &[u8] = include_bytes!("../../../../assets/tilemap-grid/Textures/Green.png.meta");

fn bind(replay: &mut Replay<'_>) -> Result {
    let install = replay.engine.ok_or("Register a compatible me-cli with the cache cook receipt protocol in --state-dir")?;
    replay.state.store.update(|catalog| { catalog.engines.push(install.root.clone()); Ok(()) })?;
    replay.state.refresh();
    replay.wait(|state| !state.snapshot.engines(Role::Cli).is_empty(), "verified CLI")
}

fn texture(root: &Path, relative: &str, data: &[u8]) -> Result {
    write(&root.join(relative), data)?;
    write(&root.join(format!("{relative}.meta")), META)
}

fn check_catalog(replay: &Replay<'_>, before: &[u8]) -> Result {
    check(fs::read(replay.state.store.path())? == before, "maintenance changed hub_projects.ron or last_opened_at")
}

pub(super) fn empty(replay: &mut Replay<'_>) -> Result {
    bind(replay)?;
    let root = replay.project("空缓存平铺工程", false)?;
    texture(&root, "Textures/Green.png", PNG)?;
    let before = fs::read(replay.state.store.path())?;
    replay.select(&root)?;
    check(!root.join("Library").exists() && !root.join("assets").exists(), "read-only scan created Library or assets")?;
    check(contains(&replay.layout(), "0 B · Empty") && !replay.state.cache_can(Action::Clean) && replay.state.cache_can(Action::Rebuild), "empty project gate differs")?;
    replay.capture("hcu-01-empty", "HubCacheRebuildBtn")?;
    replay.confirm("HubCacheRebuildBtn")?;
    replay.completed(&root, None)?;
    check(replay.state.cache.report(&root).is_some_and(|report| report.cache_files > 0), "pre-cook published no cache")?;
    check(!root.join("assets").exists() && fs::read(root.join("Textures/Green.png"))? == PNG && fs::read(root.join("Textures/Green.png.meta"))? == META, "flat source folder or metadata changed")?;
    check_catalog(replay, &before)
}

pub(super) fn long(replay: &mut Replay<'_>) -> Result {
    bind(replay)?;
    let root = replay.project("混合 图集", true)?;
    let other = replay.project("可用启动行", false)?;
    let path = crate::path_fmt::display_path(&root);
    check(path.encode_utf16().count() >= 360, "long path fixture below 360 UTF-16 units")?;
    let pack = "assets/lighting-2d-mvp";
    let files: [(&str, &[u8]); 4] = [
        ("Textures/lighting_sheet.png", include_bytes!("../../../../assets/lighting-2d-mvp/Textures/lighting_sheet.png")),
        ("Textures/lighting_sheet.png.meta", include_bytes!("../../../../assets/lighting-2d-mvp/Textures/lighting_sheet.png.meta")),
        ("Atlases/LightingMvp.spriteatlas.ron", include_bytes!("../../../../assets/lighting-2d-mvp/Atlases/LightingMvp.spriteatlas.ron")),
        ("Atlases/LightingMvp.spriteatlas.ron.meta", include_bytes!("../../../../assets/lighting-2d-mvp/Atlases/LightingMvp.spriteatlas.ron.meta")),
    ];
    for (relative, data) in files { write(&root.join(pack).join(relative), data)?; }
    let old = root.join("Library/Cache/sprite-atlas/generations/old/page-00.mcook");
    write(&old, b"old atlas page")?;
    let before = fs::read(replay.state.store.path())?;
    replay.select(&root)?;
    check(!contains(&replay.layout(), r"\?\"), "path display leaked verbatim prefix")?;
    replay.confirm("HubCacheRebuildBtn")?;
    let layout = replay.layout();
    let i = replay.index(&root)?;
    let j = replay.index(&other)?;
    check(!layout.actionable(&format!("ProjQuick_{i}")) && layout.actionable(&format!("ProjQuick_{j}")), "maintenance did not isolate launch gating by project")?;
    for id in ["HubCacheProgressCard::bar", "HubCacheProgressCard::fill"] {
        check(node(&layout, id)?.style.corner_radius == 0.0, "progress bar lost square corners")?;
    }
    replay.completed(&root, None)?;
    check(!old.exists() && root.join("Library/Cache/sprite-atlas/catalog.ron").is_file(), "rebuilt atlas did not replace the old generation")?;
    for (relative, data) in files { check(fs::read(root.join(pack).join(relative))? == data, "atlas source changed")?; }
    let log = match replay.click("HubCacheOpenLogBtn")? { Some(Effect::Reveal(path)) => path, _ => return Err("Open Logs effect missing".into()) };
    check(log.join("stdout.log").is_file() && log.join("stderr.log").is_file(), "transaction logs missing")?;
    replay.capture("hcu-03-atlas-result", "HubCacheOpenLogBtn")?;
    check_catalog(replay, &before)
}

pub(super) fn engine(replay: &mut Replay<'_>) -> Result {
    let root = replay.project("改绑 CLI", false)?;
    texture(&root, "assets/Green.png", PNG)?;
    write(&root.join(OLD), b"warm")?;
    replay.select(&root)?;
    check(replay.state.cache_can(Action::Clean) && !replay.state.cache_can(Action::Rebuild), "engine gate affected local Clean")?;
    replay.click("HubCacheBindEngineBtn")?;
    check(replay.state.page == crate::state::Page::Installs && replay.state.focus == "HubAddEngineBtn", "missing engine did not route to Installs")?;
    let install = replay.engine.ok_or("Register a compatible me-cli with the cache cook receipt protocol in --state-dir")?;
    let last_opened = replay.state.selected_row().and_then(|row| row.entry.last_opened_at);
    let second = replay.home.join("second-verified-cli");
    fs::create_dir(&second)?;
    let mut manifest = install.manifest.clone();
    manifest.cli = format!("me-cli{}", std::env::consts::EXE_SUFFIX).into();
    fs::hard_link(install.verify(Role::Cli)?, second.join(&manifest.cli))?;
    atomic_ron(&second.join(me_project::ENGINE_FILE), &manifest, false)?;
    replay.state.store.update(|catalog| { catalog.engines = vec![install.root.clone(), second]; Ok(()) })?;
    replay.state.refresh();
    replay.wait(|state| state.snapshot.engines(Role::Cli).len() == 2 && state.cache.report(&root).is_some(), "two verified CLI candidates")?;
    replay.click("Nav_Projects")?;
    check(!replay.state.cache_can(Action::Rebuild), "ambiguous CLI selection enabled Rebuild")?;
    replay.click("HubCacheBindEngineBtn")?;
    check(replay.state.focus == "HubProjEnginePickBtn" && replay.state.engine_menu, "Bind did not open engine picker")?;
    replay.click("HubProjectEngine_0")?;
    replay.wait(|state| state.cache_can(Action::Rebuild), "cache engine rebound")?;
    check(replay.state.selected_row().and_then(|row| row.entry.last_opened_at) == last_opened, "engine binding changed last_opened_at")?;
    let before = fs::read(replay.state.store.path())?;
    replay.confirm("HubCacheRebuildBtn")?;
    replay.completed(&root, None)?;
    check_catalog(replay, &before)
}

pub(super) fn cancel(replay: &mut Replay<'_>) -> Result {
    bind(replay)?;
    let root = replay.project("重烘焙回滚", false)?;
    let bad = "assets/corrupt.png";
    texture(&root, bad, b"bad image!")?;
    write(&root.join(OLD), b"warm-cache-fingerprint")?;
    let before = fs::read(replay.state.store.path())?;
    replay.select(&root)?;
    replay.confirm("HubCacheRebuildBtn")?;
    replay.completed(&root, Some("RebuildFailedRestored"))?;
    check(fs::read(root.join(OLD))? == b"warm-cache-fingerprint" && contains(&replay.layout(), "Cache Restored Intact"), "failed cook did not restore warm cache")?;
    replay.capture("hcu-08-restored", "HubCacheRetryBtn")?;
    texture(&root, bad, PNG)?;
    // Enough valid assets to keep the cook alive while the real cancel click is routed.
    for n in 0..32 { write(&root.join(format!("assets/SlowCook_{n}.png")), PNG)?; }
    replay.click("HubCacheRetryBtn")?;
    replay.wait(|state| state.cache.jobs.get(&root).is_some_and(|job| job.phase == Phase::Cooking), "cancel-enabled cook")?;
    replay.click("HubCacheCancelBtn")?;
    check(replay.state.cache.is_running(&root) && !replay.layout().actionable("HubOpenEditorBtn"), "cancel unlocked launch before drain")?;
    replay.completed(&root, Some("RebuildFailedRestored"))?;
    check(replay.state.cache.results[&root].cancelled && fs::read(root.join(OLD))? == b"warm-cache-fingerprint" &&
        replay.state.cache.report(&root).is_some_and(|report| report.health != Health::Empty), "cancel did not restore old cache")?;
    check_catalog(replay, &before)
}
