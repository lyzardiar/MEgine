//! Same-platform Linux and macOS Player exports.

mod player;
mod publish;

use crate::{audio_mixer_pack::AudioMixerPack, build_cmd::{self, NativePlayer}, export::ExportTarget,
    font_pack::{regular_source, reparse}, package_output::hash_payload_file, web_build::{WebBuildError, resolve_output}};
use me_project::{Project, active_lock::{ActiveRole, SharedProjectLock}, relative_path};
use player::{NAME, Player};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

pub(crate) const USAGE: &str = "me-cli build <project> --target linux|macos --out <dir|Game.app> [--player <executable>]";
const MAC_RESOURCES: &str = "Contents/Resources";
const MAC_PLAYER: &str = "Contents/MacOS/me-player";
const MANIFEST: &str = "build-manifest.ron";

struct Options { project: PathBuf, output: PathBuf, player: Option<PathBuf> }

fn invalid(message: impl Into<String>) -> WebBuildError { WebBuildError::new(2, "InvalidCliArguments", message, USAGE) }

impl Options {
    fn parse(args: &[String], target: ExportTarget) -> Result<Self, WebBuildError> {
        let mut args = args.iter();
        let project = args.next().filter(|arg| !arg.is_empty() && !arg.starts_with('-')).ok_or_else(|| invalid("missing <project>"))?;
        let mut selected = false;
        let mut output = None;
        let mut player = None;
        while let Some(flag) = args.next() {
            let value = args.next().filter(|arg| !arg.is_empty() && !arg.starts_with('-')).ok_or_else(|| invalid(format!("{flag} requires a value")))?;
            match flag.as_str() {
                "--target" if !selected && ExportTarget::parse(value) == Ok(target) => selected = true,
                "--out" if output.is_none() => output = Some(PathBuf::from(value)),
                "--player" if player.is_none() => player = Some(PathBuf::from(value)),
                _ => return Err(invalid(format!("unknown, duplicate or invalid desktop build argument {flag:?}"))),
            }
        }
        let output = output.ok_or_else(|| invalid("missing --out"))?;
        if target == ExportTarget::MacOs && !output.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("app")) {
            return Err(invalid("macOS --out must name a .app bundle"));
        }
        Ok(Self { project: PathBuf::from(project), output, player })
    }
}

pub(crate) fn run(args: &[String], target: ExportTarget) -> Result<(), WebBuildError> {
    let options = Options::parse(args, target)?;
    if target.name() != std::env::consts::OS {
        return Err(WebBuildError::new(4, "DesktopHostMismatch", format!("{} export requires a {} host", target.name(), target.name()),
            "Run me-cli on the requested desktop platform."));
    }
    let project = Project::open(&options.project).map_err(|error| WebBuildError::scene(&error.code, error.to_string()))?;
    if let Ok(meta) = fs::symlink_metadata(&options.output) && (!meta.is_dir() || reparse(&meta)) {
        return Err(WebBuildError::io(format!("{}: expected a regular package output directory", options.output.display())));
    }
    let output = resolve_output(&options.output).map_err(WebBuildError::io)?;
    if output.starts_with(&project.root) || project.root.starts_with(&output) {
        return Err(WebBuildError::new(2, "UnsafeOutDirInsideProject", output.display().to_string(), "Choose an --out path disjoint from the project."));
    }
    let player = Player::open(options.player, target).map_err(|error| WebBuildError::new(4, "DesktopPlayerUnavailable", error,
        "Build me-player next to me-cli or pass a same-platform, executable me-player with --player."))?;
    let stage = publish::Output::prepare(&output).map_err(WebBuildError::io)?;
    let mac = target == ExportTarget::MacOs;
    let resource_root = if mac { stage.path().join(MAC_RESOURCES) } else { stage.path().to_owned() };
    let previous = previous_export(stage.path(), &resource_root, target).map_err(WebBuildError::io)?;
    let mixer = AudioMixerPack::preflight(&project.root)?;
    let _lock = SharedProjectLock::acquire(&project.root, ActiveRole::Cli, "Build")
        .map_err(|error| WebBuildError::new(if error.is_activity_conflict() { 5 } else { 1 }, "ProjectActivityLock", error.to_string(),
            "Retry after the project cache operation finishes."))?;
    let (_, manifest) = build_cmd::build_native_project(&project.root, &resource_root, mixer, target.name(), |assets| {
        let (binary, payload, bundle_hash) = if mac {
            let binary = stage.path().join(MAC_PLAYER);
            if let Some(old) = regular_source(stage.path(), Path::new(MAC_PLAYER))? {
                if previous.as_ref().and_then(|manifest| manifest.bundle_player_hash.as_deref()) != Some(hash_payload_file(&old)?.as_str()) {
                    return Err(format!("MacPackagePlayerChanged: {}", output.join(MAC_PLAYER).display()));
                }
                fs::remove_file(&old).map_err(|error| format!("{}: {error}", old.display()))?;
            }
            fs::create_dir_all(binary.parent().expect("macOS Player directory")).map_err(|error| error.to_string())?;
            let hash = player.stage(&binary)?;
            fs::write(stage.path().join("Contents/Info.plist"), plist(&project.manifest.name)).map_err(|error| error.to_string())?;
            ("../MacOS/me-player".into(), BTreeMap::new(), Some(hash))
        } else {
            let hash = player.stage(&assets.join(NAME))?;
            (NAME.into(), BTreeMap::from([(NAME.into(), hash)]), None)
        };
        let desktop_files = Some(owned_files(assets, &resource_root, previous.and_then(|manifest| manifest.desktop_files))?);
        Ok(NativePlayer { binary, payload, bundle_hash, desktop_files })
    }).map_err(build_error)?;
    let manifest = output.join(manifest.strip_prefix(stage.path()).expect("native build manifest is in the package"));
    stage.publish(&output).map_err(WebBuildError::io)?;
    let executable = if mac { MAC_PLAYER } else { NAME };
    println!("Built {} Player at {}", target.name(), output.join(executable).display());
    println!("Build manifest at {}", manifest.display());
    Ok(())
}

fn build_error(error: build_cmd::BuildError) -> WebBuildError {
    match error {
        build_cmd::BuildError::ScenePreflight(error) => WebBuildError::scene(&error.code, error.to_string()),
        build_cmd::BuildError::AnimationPreflight(message) => WebBuildError::scene("AnimationAssetPreflightFailed", message),
        build_cmd::BuildError::Other(message) => WebBuildError::new(5, "DesktopBuildFailed", message, "Check the project inputs and output directory."),
    }
}

#[derive(Deserialize)]
struct Previous {
    target: String,
    #[serde(default)] bundle_player_hash: Option<String>,
    #[serde(default)] desktop_files: Option<BTreeMap<PathBuf, String>>,
}

fn previous_export(stage: &Path, resources: &Path, target: ExportTarget) -> Result<Option<Previous>, String> {
    let relative = resources.strip_prefix(stage).expect("native project is inside the package").join(MANIFEST);
    if let Some(manifest) = regular_source(stage, &relative)? {
        let parsed: Previous = ron::from_str(&fs::read_to_string(&manifest).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
        if parsed.target == target.name() { return Ok(Some(parsed)); }
    } else if fs::read_dir(stage).map_err(|error| error.to_string())?.next().is_none() {
        return Ok(None);
    }
    Err(format!("expected an empty directory or an existing {} package", target.name()))
}

fn owned_files(assets: &Path, old_root: &Path, old: Option<BTreeMap<PathBuf, String>>) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut files = BTreeMap::new();
    collect_files(assets, assets, &mut files)?;
    if let Some(old) = old {
        for relative in files.keys() {
            if let Some(path) = regular_source(old_root, relative)? && old.get(relative) != Some(&hash_payload_file(&path)?) {
                return Err(format!("DesktopPackageFileConflict: {}", relative.display()));
            }
        }
        for (relative, hash) in old.into_iter().filter(|(path, _)| !files.contains_key(path)) {
            if !relative_path(&relative).is_ok_and(|path| path == relative) { return Err(format!("Invalid previous desktop payload path {}", relative.display())); }
            if let Some(path) = regular_source(old_root, &relative)? && hash_payload_file(&path)? == hash {
                fs::remove_file(&path).map_err(|error| format!("{}: {error}", relative.display()))?;
            }
        }
    }
    Ok(files)
}

fn collect_files(root: &Path, directory: &Path, files: &mut BTreeMap<PathBuf, String>) -> Result<(), String> {
    let at = |error| format!("{}: {error}", directory.display());
    for entry in fs::read_dir(directory).map_err(at)? {
        let entry = entry.map_err(at)?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(at)?;
        if reparse(&meta) { return Err(format!("{}: package payload crosses a reparse point", path.display())); }
        if meta.is_dir() { collect_files(root, &path, files)?; }
        else if meta.is_file() { files.insert(path.strip_prefix(root).expect("inside package payload").to_owned(), hash_payload_file(&path)?); }
    }
    Ok(())
}

fn plist(name: &str) -> String {
    let id = blake3::hash(name.as_bytes()).to_hex();
    let name = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>()
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let id = &id.as_str()[..16];
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>{NAME}</string>
  <key>CFBundleIdentifier</key><string>com.mengine.player.app-{id}</string>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleVersion</key><string>1</string>
</dict>
</plist>
"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_options_keep_space_in_paths_and_reject_invalid_arguments() {
        let args = ["My Game", "--target", "macos", "--out", "Build/My Game.app", "--player", "Tools/Test Player"].map(String::from);
        let options = Options::parse(&args, ExportTarget::MacOs).unwrap();
        assert_eq!(options.output, Path::new("Build/My Game.app"));
        assert_eq!(options.player.as_deref(), Some(Path::new("Tools/Test Player")));
        for flags in ["--out Game", "--out Game.app --player", "--out Game.app --player A --player B", "--out Game.app --target linux"] {
            let args = format!("Project --target macos {flags}").split_whitespace().map(String::from).collect::<Vec<_>>();
            assert!(Options::parse(&args, ExportTarget::MacOs).is_err(), "{flags}");
        }
    }

    #[test]
    fn macos_plist_names_the_native_player_and_escapes_the_project_name() {
        let text = plist("My <Game> & Friends");
        assert!(text.contains("<key>CFBundleExecutable</key><string>me-player</string>"));
        assert!(text.contains("<key>CFBundleName</key><string>My &lt;Game&gt; &amp; Friends</string>"));
        assert!(text.contains("<key>CFBundlePackageType</key><string>APPL</string>"));
    }

    #[test]
    fn desktop_manifest_protects_extra_files_and_retires_unmodified_payload() {
        let root = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let previous = root.path().join("previous");
        let assets = root.path().join("assets");
        fs::create_dir(&previous).unwrap();
        fs::create_dir(&assets).unwrap();
        fs::write(previous.join("keep"), b"user file").unwrap();
        fs::write(previous.join("old"), b"original payload").unwrap();
        let owned = BTreeMap::from([(PathBuf::from("old"), hash_payload_file(&previous.join("old")).unwrap())]);

        fs::write(assets.join("keep"), b"new payload").unwrap();
        assert!(owned_files(&assets, &previous, Some(owned.clone())).unwrap_err().contains("DesktopPackageFileConflict"));
        assert_eq!(fs::read(previous.join("keep")).unwrap(), b"user file");
        assert!(previous.join("old").is_file());

        fs::rename(assets.join("keep"), assets.join("new")).unwrap();
        let recorded = owned_files(&assets, &previous, Some(owned)).unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded.contains_key(Path::new("new")));
        assert!(previous.join("keep").is_file());
        assert!(!previous.join("old").exists());
    }
}
