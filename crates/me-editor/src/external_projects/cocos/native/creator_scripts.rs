//! Copy explicitly selected authoring sources into a private, unpublished project.
use super::error;
use crate::external_projects::source::check_chain;
use me_project::creator_scripts::{SETTINGS_PATH, SOURCE_DIR};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::Path,
};

const MAX_ENTRIES: usize = 4096;
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;

fn plain(path: &Path) -> Result<(), String> {
    check_chain(path)
        .map_err(|_| format!("Invalid or linked Creator script input: {}", path.display()))
}

fn copy_file(
    input: &Path,
    target: &Path,
    remaining: &mut usize,
    settings: bool,
) -> Result<(), String> {
    plain(input)?;
    let mut bytes = Vec::new();
    let limit = (*remaining).min(if settings {
        1024 * 1024
    } else {
        MAX_FILE_BYTES
    });
    me_project::open_plain_file(input, false, false)
        .map_err(error)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > limit {
        return Err(format!(
            "Creator script file or bundle too large: {}",
            input.display()
        ));
    }
    *remaining -= bytes.len();
    if settings
        && !serde_json::from_slice::<serde_json::Value>(
            bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
        )
        .map_err(error)?
        .is_object()
    {
        return Err("Expected a JSON object in ProjectSettings/CreatorScripts.json".into());
    }
    fs::File::create_new(target)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(error)
}

pub(super) fn install(bundle: &Path, project: &Path) -> Result<(), String> {
    let settings = project.join(SETTINGS_PATH);
    let settings_dir = settings.parent().expect("project settings directory");
    fs::create_dir_all(settings_dir).map_err(error)?;
    plain(settings_dir)?;
    let mut remaining = MAX_TOTAL_BYTES;
    copy_file(&bundle.join(SETTINGS_PATH), &settings, &mut remaining, true)?;

    // Every output in the source tree is created exclusively, including its root.
    let root = Path::new(SOURCE_DIR);
    plain(&bundle.join(root))?;
    fs::create_dir(project.join(root)).map_err(error)?;
    let mut pending = vec![root.to_path_buf()];
    let mut seen = HashSet::new();
    while let Some(dir) = pending.pop() {
        let input_dir = bundle.join(&dir);
        plain(&input_dir)?;
        let _pin = me_project::pin_plain_directory(&input_dir).map_err(error)?;
        for entry in fs::read_dir(input_dir).map_err(error)? {
            let entry = entry.map_err(error)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid Creator script filename")?;
            let relative = dir.join(&name);
            if name.contains('\\')
                || name.chars().any(char::is_control)
                || me_project::relative_path(Path::new(&name)).is_err()
                || relative.components().count() > 32
                || relative.as_os_str().len() > 1024
                || seen.len() >= MAX_ENTRIES
                || !seen.insert(relative.to_string_lossy().to_lowercase())
            {
                return Err(format!(
                    "Invalid, duplicate or excessive Creator script entry: {}",
                    relative.display()
                ));
            }
            let source = entry.path();
            plain(&source)?;
            let kind = entry.file_type().map_err(error)?;
            let output = project.join(&relative);
            if kind.is_dir() {
                fs::create_dir(output).map_err(error)?;
                pending.push(relative);
            } else if kind.is_file()
                && [".ts", ".js", ".json", ".ts.meta", ".js.meta"]
                    .iter()
                    .any(|ext| name.ends_with(ext))
            {
                copy_file(&source, &output, &mut remaining, false)?;
            } else {
                return Err(format!(
                    "Unsupported Creator script entry: {}",
                    relative.display()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::StagingDir;
    use serde_json::json;
    use std::ffi::OsString;

    #[test]
    fn creator_script_bundle_preserves_bytes_and_existing_files() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let source = temp.path().join("Source");
        let project = temp.path().join("Output");
        let input = source.join("CreatorScripts/ui");
        let output = project.join("CreatorScripts/ui");
        fs::create_dir_all(source.join("ProjectSettings")).unwrap();
        fs::create_dir_all(&input).unwrap();
        let descriptor = br#"{"schemaVersion":1}"#;
        fs::write(source.join(SETTINGS_PATH), descriptor).unwrap();
        let inputs = [
            ("menu.ts", "export const text = '英雄';\r\n"),
            ("other.js", ""),
            ("menu.ts.meta", "{}"),
            ("other.js.meta", "{}"),
            ("data.json", "[]"),
        ];
        for (name, contents) in inputs {
            fs::write(input.join(name), contents).unwrap();
        }
        install(&source, &project).unwrap();
        assert_eq!(fs::read(project.join(SETTINGS_PATH)).unwrap(), descriptor);
        for (name, contents) in inputs {
            assert_eq!(fs::read_to_string(output.join(name)).unwrap(), contents);
        }
        fs::write(project.join(SETTINGS_PATH), b"existing").unwrap();
        assert!(install(&source, &project).is_err());
        assert_eq!(fs::read(project.join(SETTINGS_PATH)).unwrap(), b"existing");
        assert_eq!(fs::read(source.join(SETTINGS_PATH)).unwrap(), descriptor);
    }

    #[test]
    fn creator_script_bundle_enforces_byte_limits_before_writing() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let source = temp.path().join("component.ts");
        let dest = temp.path().join("output.ts");
        fs::write(&source, "export {};").unwrap();
        let mut remaining = 3;
        assert!(copy_file(&source, &dest, &mut remaining, false).is_err());
        assert!(!dest.exists());
        assert_eq!(remaining, 3);
        fs::File::create(&source)
            .unwrap()
            .set_len((MAX_FILE_BYTES + 1) as u64)
            .unwrap();
        let mut remaining = MAX_TOTAL_BYTES;
        assert!(copy_file(&source, &dest, &mut remaining, false).is_err());
        assert!(!dest.exists());
    }

    #[cfg(unix)]
    #[test]
    fn creator_script_bundle_rejects_linked_source_directories() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let source = temp.path().join("Source");
        let outside = temp.path().join("Elsewhere");
        let out = temp.path().join("Output");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(source.join("ProjectSettings")).unwrap();
        fs::write(source.join(SETTINGS_PATH), "{}").unwrap();
        std::os::unix::fs::symlink(outside, source.join(SOURCE_DIR)).unwrap();
        assert!(install(&source, &out).unwrap_err().contains("linked"));
        assert!(!out.join(SOURCE_DIR).exists());
    }

    #[test]
    fn creator_script_bundle_rejects_invalid_selection_and_aborts_publication() {
        let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
        let workspace = temp.path();
        let cocos = workspace.join("Game");
        super::super::tests::fixture(&cocos);
        let source = workspace.join("Source");
        fs::create_dir_all(source.join("ProjectSettings")).unwrap();
        fs::create_dir_all(source.join(SOURCE_DIR)).unwrap();
        let recipe = workspace.join("test.meimport.json");
        let dest = workspace.join("Native");
        let args: Vec<OsString> = vec![
            "--import-cocos".into(),
            cocos.into_os_string(),
            "--import-to".into(),
            dest.clone().into_os_string(),
            "--import-recipe".into(),
            recipe.clone().into_os_string(),
        ];
        let select = |folder| {
            fs::write(
                &recipe,
                json!({
                    "schemaVersion":1,"documents":["assets/Menu.prefab"],"creatorScripts":folder
                })
                .to_string(),
            )
            .unwrap()
        };
        for invalid in ["../Source", "Game", "Missing", "Source/CreatorScripts"] {
            select(invalid);
            assert!(super::super::parse(&args).is_err());
        }
        select("Source");
        super::super::parse(&args).unwrap();
        fs::write(source.join(SETTINGS_PATH), "[]").unwrap();
        assert!(
            super::super::import(&args)
                .unwrap_err()
                .contains("JSON object")
        );
        assert!(!dest.exists());
        fs::write(source.join(SETTINGS_PATH), "{}").unwrap();
        let invalid = source.join(SOURCE_DIR).join("bad.bin");
        fs::write(&invalid, "original").unwrap();
        assert!(
            super::super::import(&args)
                .unwrap_err()
                .contains("Unsupported Creator script entry")
        );
        assert!(!dest.exists());
        assert_eq!(fs::read(invalid).unwrap(), b"original");
    }
}
