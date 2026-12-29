use std::{env, fs, path::PathBuf, time::Duration};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let exe = env::current_exe().unwrap();
    let role = match exe.file_stem().unwrap().to_str().unwrap() {
        "editor" => "Editor", "player" => "Player", "cli" => "Cli", _ => unreachable!(),
    };
    let version = env!("RETRY_FIXTURE_VERSION");
    let build = env!("RETRY_FIXTURE_BUILD");
    let schema: u32 = env!("RETRY_FIXTURE_SCHEMA").parse().unwrap();
    if args.get(1).is_some_and(|arg| arg == "--engine-info") {
        println!("(schema_version:{schema},engine_version:{version:?},build_id:{build:?},host_os:{:?},host_arch:{:?},role:{role})", env::consts::OS, env::consts::ARCH);
        return;
    }
    if role == "Cli" && args.get(1).is_some_and(|arg| arg == "new") {
        scaffold(&args, exe.parent().unwrap(), version, build, schema);
        return;
    }
    let arg = |flag| PathBuf::from(&args[args.iter().position(|arg| arg == flag).unwrap() + 1]);
    let project = arg("--project");
    let scene = arg("--scene");
    let result = arg("--hub-result");
    let behavior = fs::read_to_string(project.join(&scene)).unwrap();
    if behavior == "timeout" { std::thread::sleep(Duration::from_secs(60)); }
    if behavior == "handoff" { wait_for_file(&result.with_extension("start")); }
    let activity_root = project.clone();
    let (status, code) = if behavior == "failed" { ("Failed", "Some(\"SceneLoadFailed\")") } else { ("Ready", "None") };
    let pid = std::process::id();
    let (schema, pid, role, version, build, project, scene) = match behavior.as_str() {
        "schema" => (schema + 1, pid, role, version, build, project, scene),
        "pid" => (schema, pid + 1, role, version, build, project, scene),
        "role" => (schema, pid, "Cli", version, build, project, scene),
        "version" => (schema, pid, role, "0.0.0", build, project, scene),
        "build" => (schema, pid, role, version, "other", project, scene),
        "project" => (schema, pid, role, version, build, project.join("other"), scene),
        "scene" => (schema, pid, role, version, build, project, PathBuf::from("other.mscene.ron")),
        _ => (schema, pid, role, version, build, project, scene),
    };
    println!("{}", exe.parent().unwrap().file_name().unwrap().to_string_lossy());
    let report = format!("(schema_version:{schema},pid:{pid},role:{role},engine_version:{version:?},build_id:{build:?},project:{project:?},scene:{scene:?},status:{status},error_code:{code},message:None)");
    let temporary = result.with_extension("tmp");
    let activity = (status == "Ready" && behavior != "unlocked-ready").then(|| {
        let library = activity_root.join("Library");
        let sentinel = fs::File::options().read(true).write(true).open(library.join(".project-active.lock")).unwrap();
        sentinel.try_lock_shared().unwrap();
        let session_path = library.join(".active-sessions").join(format!("{pid}-c0ffee00.ron"));
        fs::write(&session_path, format!("(schema_version:{schema},pid:{pid},role:{role},mode:Shared,operation:\"Run\",engine_version:{version:?},build_id:{build:?},started_at_ms:0)")).unwrap();
        let session = fs::File::open(&session_path).unwrap();
        session.try_lock_shared().unwrap();
        (sentinel, session, session_path)
    });
    fs::write(&temporary, report).unwrap();
    fs::rename(temporary, &result).unwrap();
    if activity.is_some() && env::var_os("MENGINE_HUB_READY_ACK").is_some_and(|value| value == "1") {
        wait_for_file(&result.with_extension("ack"));
    }
    if matches!(behavior.as_str(), "handoff" | "unlocked-ready") {
        wait_for_file(&result.with_extension("exit"));
    }
    if let Some((_sentinel, session, session_path)) = activity {
        drop(session);
        fs::remove_file(session_path).unwrap();
    }
}

fn wait_for_file(path: &std::path::Path) {
    for _ in 0..1200 {
        if path.is_file() { return; }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("missing {}", path.display());
}

fn scaffold(args: &[std::ffi::OsString], engine: &std::path::Path, version: &str, build: &str, schema: u32) {
    let path = PathBuf::from(&args[2]);
    let option = |flag: &str| args.iter().position(|arg| arg == flag).and_then(|index| args[index + 1].to_str());
    let flag = option("--template").unwrap_or("3d");
    let name = option("--name").unwrap_or_else(|| path.file_name().unwrap().to_str().unwrap()).trim();
    if engine.join("io-failure").exists() {
        eprintln!("ScaffoldFailed: fixture I/O failure");
        std::process::exit(3);
    }
    let old_templates = engine.join("old-templates").exists();
    let template = match flag {
        "2d" => "Canvas2D",
        "3d" => "Basic3D",
        "pixel-2d" if !old_templates => "Pixel2D",
        "empty" if !old_templates => "Empty",
        "cavern-lantern" if !old_templates => "CavernLantern",
        "cavern-lantern" => {
            eprintln!("InvalidArgument: expected 2d, pixel-2d, 3d or empty, got {flag:?}");
            std::process::exit(2);
        }
        _ => {
            eprintln!("InvalidArgument: expected 2d or 3d, got {flag:?}");
            std::process::exit(2);
        }
    };
    fs::create_dir(&path).unwrap();
    let (startup, scenes) = if template == "CavernLantern" { sample_files(&path) } else {
        let startup = "Main.mscene.ron";
        fs::write(path.join(startup), "ready").unwrap();
        (startup.into(), "None".into())
    };
    fs::write(path.join("meproject.ron"), format!("(schema_version:{schema},name:{name:?},engine_version:{version:?},engine_build:Some({build:?}),template:Some({template}),startup_scene:{startup:?},script_entry:\"\",scenes:{scenes})")).unwrap();
}

fn sample_files(path: &std::path::Path) -> (String, String) {
    const ROOT: &str = "assets/canvas-platformer-sample";
    const STARTUP: &str = "scenes/Main.mscene.ron";
    let files = [(STARTUP, "Scene", Some(true)), ("scenes/BenchmarkRun.mscene.ron", "Scene", Some(false)),
        ("Scripts/StageManager.js", "Script", None), ("Textures/HeroSheet.png", "Sprite", None)];
    let mut entries = Vec::new();
    for (index, (file, importer, enabled)) in files.iter().copied().enumerate() {
        let relative = format!("{ROOT}/{file}");
        let guid = format!("((1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,{index}))");
        let asset = path.join(&relative);
        fs::create_dir_all(asset.parent().unwrap()).unwrap();
        fs::write(asset, if enabled.is_some() { "ready" } else { "" }).unwrap();
        fs::write(path.join(format!("{relative}.meta")), format!("(schema_version:2,guid:{guid},importer:{importer})")).unwrap();
        if let Some(enabled) = enabled { entries.push(format!("(guid:{guid},path:{relative:?},enabled:{enabled})")); }
    }
    (format!("{ROOT}/{STARTUP}"), format!("Some([{}])", entries.join(",")))
}
