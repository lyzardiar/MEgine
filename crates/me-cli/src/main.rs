//! MEngine v2 Layer-5 CLI (`me-cli`):
//! Project creation, validation, tests, exports, benchmarks and headless MCP.

mod android_build;
mod android_payload;
mod audio_assets;
mod audio_mixer_pack;
mod bake_lighting;
mod bench;
mod build_cmd;
mod cook;
mod desktop_build;
mod dlc;
mod export;
mod font_pack;
mod localization_pack;
mod navmesh_pack;
mod package_output;
mod package_scenes;
mod packages;
mod physics_material_pack;
mod project_checks;
mod project_data_pack;
mod render_texture_pkg;
mod mesh_texture_pkg;
mod surface_shader_pack;
mod raw_image_pkg;
mod scaffold;
mod script_imports;
mod sprite_normals;
mod toolchain_check;
mod typed_data;
mod web_build;
mod web_cook;
mod web_manifest;
mod windows_args;

use me_agent::mcp::{handle_mcp_jsonrpc, serve_http_once};
use me_agent::{AgentHost, AgentKernel, AgentSandboxConfig};
use me_app::{App, CorePlugin};
use me_render::RenderPlugin;
use me_scene::ScenePlugin;
use std::io::{BufRead, Write};
use std::path::PathBuf;

fn print_usage() {
    println!("MEngine v2 CLI (me-cli)");
    println!("Usage:");
    println!("  me-cli new <dir> [--template 2d|pixel-2d|3d|empty|cavern-lantern] [--name NAME]");
    println!("  {}", packages::USAGE);
    for line in dlc::USAGE.lines() { println!("  {line}"); }
    for usage in project_checks::USAGE { println!("  {usage}"); }
    println!("  {}", bake_lighting::USAGE);
    println!("  {}", bake_lighting::gi_lightmaps::USAGE);
    println!("  me-cli export-log <player|editor> <new-file>");
    println!("  me-cli cook <project> [--clean] [--bench-warm-load]  Parallel texture, glTF and audio cook into Library/Cache");
    println!("  me-cli build <project> [--target windows|linux|macos|web-wasm|android-apk] --out <dir>");
    println!("  {}", windows_args::USAGE);
    println!("  {}", desktop_build::USAGE);
    println!("  me-cli build <project> --target web-wasm --out <dir> [--preset auto|full|game-3d|game-2d|minimal-scene] [--features <csv>] [--without <csv>] [--release | --debug] [--scene <path>]");
    println!("  me-cli build <project> --target web-wasm --single-js --out <file.js|file.mjs> [--preset ...] [--features <csv>] [--without <csv>] [--release | --debug] [--scene <path>]");
    println!("  {}", web_build::engine_only::USAGE);
    println!("  {}", android_build::USAGE.trim_start_matches("Usage: "));
    println!("  me-cli bench [--scene <dir>] [--out <json>]");
    println!("  me-cli agent-serve [--stdio | --http 127.0.0.1:47890 --token <secret>]");
}

fn run_agent_stdio() -> Result<(), String> {
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(ScenePlugin);
    let kernel = AgentKernel::new(AgentSandboxConfig::default());
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(req) => {
                let mut host = AgentHost {
                    app: &mut app,
                    renderer: None,
                };
                handle_mcp_jsonrpc(&kernel, &mut host, &req)
            }
            Err(err) => serde_json::json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": err.to_string() }
            }),
        };
        writeln!(stdout, "{resp}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run_agent_http(addr: &str, token: Option<String>) -> Result<(), String> {
    if !addr.starts_with("127.0.0.1:") && !addr.starts_with("localhost:") {
        return Err("MCP HTTP bind address must be loopback (127.0.0.1:<port>)".into());
    }
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(ScenePlugin);
    let mut cfg = AgentSandboxConfig {
        bind_addr: addr.to_string(),
        ..Default::default()
    };
    if let Some(tok) = token {
        cfg.bearer_token = tok;
    }
    let kernel = AgentKernel::new(cfg);
    let server = tiny_http::Server::http(addr).map_err(|e| e.to_string())?;
    println!("me-cli agent-serve listening on http://{}", server.server_addr());
    loop {
        let mut host = AgentHost {
            app: &mut app,
            renderer: None,
        };
        match serve_http_once(&server, &kernel, &mut host) {
            Ok(true) => {}
            Ok(false) => std::thread::sleep(std::time::Duration::from_millis(5)),
            Err(err) => tracing::warn!(error = %err, "MCP HTTP request error"),
        }
    }
}

mod editor_scenes;

fn main() {
    let os_args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(windows)]
    if os_args == ["--android-host-libclang-path"] {
        match me_cli::android_apk::probe_host_libclang() {
            Ok(path) => println!("{}", path.display()),
            Err(error) => {
                eprintln!("{}", error.message);
                std::process::exit(error.exit);
            }
        }
        return;
    }
    if os_args == ["--engine-info"] {
        me_project::print_engine_info(me_project::Role::Cli);
        return;
    }
    if os_args.first().is_some_and(|arg| arg == "packages") {
        if let Err((exit, error)) = packages::run(&os_args[1..]) {
            eprintln!("{error}");
            std::process::exit(exit);
        }
        return;
    }
    if os_args.first().is_some_and(|arg| arg == "dlc") {
        if let Err((exit, error)) = dlc::run(&os_args[1..]) {
            eprintln!("{error}");
            std::process::exit(exit);
        }
        return;
    }
    if os_args.first().is_some_and(|arg| arg == "build") && os_args[1..].iter().any(|arg| arg == "--help" || arg == "-h") {
        print_usage();
        return;
    }
    if matches!(os_args.first().and_then(|arg| arg.to_str()), Some("validate" | "doctor" | "test" | "migrate-meta" | "script-sdk")) {
        if let Err(exit) = project_checks::run(&os_args) {
            std::process::exit(exit);
        }
        return;
    }
    if os_args.first().is_some_and(|arg| arg == "new") {
        match scaffold::run(&os_args[1..]) {
            Ok(path) => println!("Created MEngine v2 project at {}", path.display()),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(if err.code == "InvalidArgument" { 2 } else { 3 });
            }
        }
        return;
    }
    me_base::init_telemetry(false);
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let editor_build = args.first().is_some_and(|arg| arg == "editor-build");
    if let Err(error) = editor_scenes::configure(&mut args) {
        eprintln!("Invalid editor build inputs: {error}");
        emit_editor_build_diagnostic("InvalidEditorBuildInputs", "Save the scene list and reopen Build Settings before retrying.");
        std::process::exit(2);
    }
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return;
    };

    let result: Result<(), String> = match cmd {
        "bake-lighting" => bake_lighting::run(&args[1..]),
        "bake-lightmaps" => bake_lighting::gi_lightmaps::run(&args[1..]),
        "export-log" => export_log(&args[1..]),
        "cook" => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| "missing <project>".to_string());
            let clean = args.iter().any(|a| a == "--clean");
            let bench_warm_load = args.iter().any(|a| a == "--bench-warm-load");
            dir.and_then(|d| {
                let delegation = std::env::var_os(me_project::active_lock::HUB_LOCK_TX);
                let token = match delegation.as_deref() {
                    Some(value) => Some(value.to_str().ok_or_else(|| {
                        format!("{} must be valid UTF-8", me_project::active_lock::HUB_LOCK_TX)
                    })?),
                    None => None,
                };
                let s = match cook::cook_locked(&d, clean, token, bench_warm_load) {
                    Ok(summary) => summary,
                    Err(err) if err.is_activity_conflict() => {
                        eprintln!("me-cli error: {err}");
                        std::process::exit(5);
                    }
                    Err(err) => return Err(err.to_string()),
                };
                if s.sprite_atlases_cooked != 0 {
                    println!("Sprite Atlas catalog: {} atlas(es), {} page(s)", s.sprite_atlases_cooked, s.sprite_atlas_pages);
                }
                if s.audio_clips_cooked != 0 { println!("Cooked {} audio clip(s)", s.audio_clips_cooked); }
                if s.fonts_packaged != 0 {
                    println!("Font dependencies: {} file(s), {} bytes", s.fonts_packaged, s.font_bytes);
                }
                if bench_warm_load {
                    println!(
                        "Cooked {} textures, {} meshes ({} tris, {:.2} MB) in {:.2}s ({:.1} MB/s) | warm rkyv+mmap load: {:.2} ms",
                        s.textures_cooked,
                        s.meshes_cooked,
                        s.total_triangles,
                        s.source_bytes as f64 / (1024.0 * 1024.0),
                        s.cook_seconds,
                        s.throughput_mb_s,
                        s.warm_load_ms,
                    );
                } else {
                    println!(
                        "Cooked {} textures, {} meshes ({} tris, {:.2} MB) in {:.2}s ({:.1} MB/s)",
                        s.textures_cooked,
                        s.meshes_cooked,
                        s.total_triangles,
                        s.source_bytes as f64 / (1024.0 * 1024.0),
                        s.cook_seconds,
                        s.throughput_mb_s,
                    );
                }
                if token.is_some() {
                    use me_project::cache_verify::{COOK_RECEIPT_PREFIX, CacheCookReceipt};
                    let receipt = CacheCookReceipt { textures_cooked: s.textures_cooked, meshes_cooked: s.meshes_cooked,
                        sprite_atlases_cooked: s.sprite_atlases_cooked, sprite_atlas_pages: s.sprite_atlas_pages };
                    let receipt = ron::to_string(&receipt).map_err(|err| err.to_string())?;
                    println!("{COOK_RECEIPT_PREFIX}{receipt}");
                }
                Ok(())
            })
        }
        "build" => {
            let target_str = match args.iter().position(|arg| arg == "--target") {
                Some(i) => match args.get(i + 1).filter(|value| !value.starts_with("--")) {
                    Some(value) => value.as_str(),
                    None => fail_web_build(android_build::invalid("--target requires a value"), editor_build),
                },
                None => "windows",
            };
            let target = export::ExportTarget::parse(target_str).unwrap_or_else(|message| {
                fail_web_build(web_build::WebBuildError::new(2, "UnsupportedExportTarget", message, "Pass --target windows, linux, macos, web-wasm or android-apk."), editor_build)
            });
            if target != export::ExportTarget::WebWasm && args[1..].iter().any(|arg| matches!(arg.as_str(), "--single-js" | "--preset" | "--features" | "--without")) {
                fail_web_build(web_build::WebBuildError::new(2, "InvalidCliArguments", "--single-js, --preset, --features and --without require --target web-wasm", web_build::USAGE), editor_build);
            }
            if matches!(target, export::ExportTarget::Linux | export::ExportTarget::MacOs) {
                if let Err(error) = desktop_build::run(&args[1..], target) { fail_web_build(error, editor_build); }
                return;
            }
            if target != export::ExportTarget::Windows && args[1..].iter().any(|flag| matches!(flag.as_str(), "--exe-name" | "--player" | "--runtime")) {
                fail_web_build(windows_args::invalid("--exe-name and --runtime require Windows. --player requires a desktop target."), editor_build);
            }
            if target == export::ExportTarget::AndroidApk {
                if let Err(error) = android_build::run(&args[1..]) { fail_web_build(error, editor_build); }
                return;
            }
            if args[1..].iter().any(|arg| matches!(arg.as_str(), "--abi" | "--package-id")) {
                fail_web_build(android_build::invalid("--abi and --package-id require --target android-apk"), editor_build);
            }
            if target == export::ExportTarget::WebWasm {
                if let Err(error) = web_build::run(&args[1..]) { fail_web_build(error, editor_build); }
                return;
            }
            let (project, out_dir, options) = windows_args::parse(&args[1..]).unwrap_or_else(|err| fail_web_build(err, editor_build));
            project.canonicalize().map_err(|err| format!("{}: {err}", project.display())).and_then(|root| {
                let mixer = audio_mixer_pack::AudioMixerPack::preflight(&root).unwrap_or_else(|error| fail_web_build(error, editor_build));
                let _cache_lock = match me_project::active_lock::SharedProjectLock::acquire(&root, me_project::active_lock::ActiveRole::Cli, "Build") {
                    Ok(lock) => lock,
                    Err(err) if err.is_activity_conflict() => {
                        eprintln!("me-cli error: {err}");
                        if editor_build {
                            emit_editor_build_diagnostic(&err.code, "Retry after the project cache operation finishes.");
                        }
                        std::process::exit(5);
                    }
                    Err(err) => return Err(err.to_string()),
                };
                let (s, manifest) = match build_cmd::build_project_with_options(&root, &out_dir, mixer, options) {
                    Ok(package) => package,
                    Err(build_cmd::BuildError::ScenePreflight(error)) => {
                        drop(_cache_lock);
                        eprintln!("me-cli error: {error}");
                        if editor_build {
                            emit_editor_build_diagnostic(&error.code, "Check the referenced asset and its .meta file in the build log.");
                        }
                        std::process::exit(3);
                    }
                    Err(build_cmd::BuildError::AnimationPreflight(message)) => {
                        drop(_cache_lock);
                        fail_web_build(web_build::WebBuildError::new(3, "AnimationAssetPreflightFailed", message, "Inspect the referenced motion, Sprite and sidecars."), editor_build);
                    }
                    Err(build_cmd::BuildError::Other(message)) => return Err(message),
                };
                println!(
                    "Built {:?} package at {} ({} textures, {} meshes, manifest: {})",
                    target,
                    out_dir.display(),
                    s.textures_cooked,
                    s.meshes_cooked,
                    manifest.display()
                );
                Ok(())
            })
        }
        "build-engine" => {
            if let Err(error) = web_build::engine_only::run(&args[1..]) {
                fail_web_build(error, editor_build);
            }
            return;
        }
        "bench" => {
            let scene_dir = args
                .iter()
                .position(|a| a == "--scene")
                .and_then(|i| args.get(i + 1))
                .map(PathBuf::from);
            let out_path = args
                .iter()
                .position(|a| a == "--out")
                .and_then(|i| args.get(i + 1))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("tmp/docs-artifacts/M5/m5_bench.json"));
            bench::run_benchmark(scene_dir.as_deref(), &out_path).map(|r| {
                println!("=== M5 Full-Stack Benchmark (Release) ===");
                println!("Adapter            : {} ({})", r.adapter, r.backend);
                if let Some(c) = &r.sample_cook {
                    println!(
                        "AAA Sample Cook    : {} textures, {} meshes ({} tris) in {:.2}s ({:.1} MB/s) | warm load: {:.2} ms",
                        c.textures_cooked,
                        c.meshes_cooked,
                        c.total_triangles,
                        c.cook_seconds,
                        c.throughput_mb_s,
                        c.warm_load_ms
                    );
                }
                if let Some(a) = &r.aaa_gpu_1440p {
                    println!(
                        "AAA GPU @1440p     : {} meshes ({} tris) -> {:.3} ms ({:.1} FPS, mean_luma={:.3}, png={})",
                        a.meshes_uploaded,
                        a.total_triangles,
                        a.render_1440p_avg_ms,
                        a.render_1440p_fps,
                        a.mean_luma,
                        a.capture_png
                    );
                }
                println!(
                    "1440p PBR (256 obj): {:.3} ms ({:.1} FPS, mean_luma={:.3})",
                    r.pbr_1440p_avg_ms, r.pbr_1440p_fps, r.pbr_1440p_mean_luma
                );
                println!(
                    "Full-Stack 1k Sim  : {:.3} ms ({:.1} FPS) [ECS+QuickJS+Rapier3D+Kira+Anim]",
                    r.full_stack_1k_avg_ms, r.full_stack_1k_fps
                );
                println!("Report saved to {}", out_path.display());
            })
        }
        "agent-serve" => {
            if let Some(i) = args.iter().position(|a| a == "--http") {
                let addr = args.get(i + 1).map(|s| s.as_str()).unwrap_or("127.0.0.1:47890");
                let token = args
                    .iter()
                    .position(|a| a == "--token")
                    .and_then(|t| args.get(t + 1))
                    .cloned();
                run_agent_http(addr, token)
            } else {
                run_agent_stdio()
            }
        }
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("unknown subcommand `{other}`")),
    };

    if let Err(err) = result {
        if cmd == "build" && let Some(error) = web_build::animation_error(&err) { fail_web_build(error, editor_build); }
        eprintln!("me-cli error: {err}");
        if editor_build {
            emit_editor_build_diagnostic("WindowsPackagingFailed", "Check the first failure in the build log and verify the output folder is writable.");
        }
        std::process::exit(1);
    }
}

fn export_log(args: &[String]) -> Result<(), String> {
    let usage = "me-cli export-log <player|editor> <new-file>";
    let [source, destination] = args else { return Err(usage.into()); };
    let path = match source.as_str() {
        "player" => me_base::telemetry::player_log_path(),
        "editor" => me_base::telemetry::editor_log_path(),
        _ => return Err(usage.into()),
    }.ok_or("Log directory unavailable")?;
    let bytes = me_base::telemetry::export_log(&path, std::path::Path::new(destination)).map_err(|error| format!("{}: {error}", path.display()))?;
    println!("Exported {bytes} bytes to {destination}");
    Ok(())
}

fn fail_web_build(error: web_build::WebBuildError, editor_build: bool) -> ! {
    eprintln!("{error}");
    if editor_build {
        emit_editor_build_diagnostic(&error.code, &error.hint);
    }
    std::process::exit(error.exit);
}

/// Keep this record last. Editor surfaces consume the code and authored action;
/// interpolated paths, compiler output and tool arguments stay in the full log.
fn emit_editor_build_diagnostic(code: &str, hint: &str) {
    if let Ok(record) = serde_json::to_string(&(code, hint)) {
        eprintln!("MENGINE_EDITOR_BUILD_ERROR {record}");
    }
}
