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
    let arg = |flag| PathBuf::from(&args[args.iter().position(|arg| arg == flag).unwrap() + 1]);
    let project = arg("--project");
    let scene = arg("--scene");
    let result = arg("--hub-result");
    let behavior = fs::read_to_string(project.join(&scene)).unwrap();
    if behavior == "timeout" { std::thread::sleep(Duration::from_secs(60)); }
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
    fs::write(&temporary, report).unwrap();
    fs::rename(temporary, result).unwrap();
}
