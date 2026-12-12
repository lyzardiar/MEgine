//! Lossless edits to the authored project manifest's build-scene fields.

use crate::{PROJECT_FILE, Project, ProjectError, ProjectManifest, ProjectSceneEntry, Result, cache_paths::is_reparse_or_symlink, publish::atomic_bytes_checked};
use serde::Deserialize;
use std::{cmp::Reverse, fs, ops::Range, path::Path};

impl Project {
    pub fn save_build_scene_list(root: &Path, expected: &[u8], scenes: &[ProjectSceneEntry]) -> Result<Vec<u8>> {
        let path = root.join(PROJECT_FILE);
        check_revision(&path, expected)?;
        let (mut project, source) = Self::open_with_manifest_source(root)?;
        if source != expected { return Err(changed(&path)); }
        let path = project.root.join(PROJECT_FILE);
        let original = project.manifest.clone();
        project.manifest.scenes = Some(scenes.to_vec());
        project.manifest.sync_scene_startup();
        project.scene_list()?;
        let next = edit_scene_fields(&source, &original, &project.manifest)
            .map_err(|message| ProjectError::at("CannotPreserveManifest", &path, message))?;
        let parsed = ProjectManifest::from_ron_bytes(&next)?;
        if parsed.scenes != project.manifest.scenes || parsed.startup_scene != project.manifest.startup_scene {
            return Err(ProjectError::at("CannotPreserveManifest", &path, "the edited fields did not round-trip. Edit the manifest directly."));
        }
        check_revision(&path, expected)?;
        if next == source { return Ok(next); }

        let mut backup_dir = project.root.clone();
        for segment in ["tmp", "docs-artifacts", "builds"] {
            backup_dir.push(segment);
            let failed = |error| ProjectError::at("WriteManifestBackupFailed", &backup_dir, error);
            if let Err(error) = fs::create_dir(&backup_dir) && error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(failed(error));
            }
            let metadata = fs::symlink_metadata(&backup_dir).map_err(failed)?;
            if !metadata.is_dir() || is_reparse_or_symlink(&metadata) {
                return Err(ProjectError::at("WriteManifestBackupFailed", &backup_dir, "expected a plain backup directory"));
            }
        }
        let backup = backup_dir.join("meproject.ron.bak");
        atomic_bytes_checked(&backup, &backup_dir, &source, true, || Ok(()))?;
        atomic_bytes_checked(&path, &project.root, &next, true, || check_revision(&path, expected))?;
        Ok(next)
    }
}

fn changed(path: &Path) -> ProjectError {
    ProjectError::at("ManifestChanged", path, "Manifest changed on disk. Reopen settings before saving.")
}

fn check_revision(path: &Path, expected: &[u8]) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|_| changed(path))?;
    if expected.is_empty() || !metadata.is_file() || is_reparse_or_symlink(&metadata) {
        return Err(changed(path));
    }
    if fs::read(path).map_err(|_| changed(path))? != expected { return Err(changed(path)); }
    Ok(())
}

const UNSUPPORTED: &str = "Cannot locate the scene fields safely. Edit meproject.ron directly.";
const ANNOTATED: &str = "Scenes contains comments or extension fields. Edit meproject.ron directly to preserve them.";

fn edit_scene_fields(source: &[u8], original: &ProjectManifest, updated: &ProjectManifest) -> std::result::Result<Vec<u8>, String> {
    if original.scenes == updated.scenes && original.startup_scene == updated.startup_scene { return Ok(source.to_vec()); }
    let source = std::str::from_utf8(source).map_err(|error| error.to_string())?;
    let fields = top_level_fields(source)?;
    let mut edits = Vec::new();
    if original.startup_scene != updated.startup_scene {
        let startup = fields.startup_scene.ok_or(UNSUPPORTED)?;
        let text = ron::to_string(&updated.startup_scene).map_err(|error| error.to_string())?;
        edits.push((startup.range, text));
    }
    if original.scenes != updated.scenes {
        let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
        let serialized = ron::ser::to_string_pretty(&updated.scenes, ron::ser::PrettyConfig::default())
            .map_err(|error| error.to_string())?.replace('\n', &format!("{newline}    "));
        if let Some(value) = fields.scenes {
            if value.comment || !plain_scenes(&source[value.range.clone()]) { return Err(ANNOTATED.into()); }
            edits.push((value.range, serialized));
        } else {
            edits.push((fields.close..fields.close, format!("{newline}    scenes: {serialized},{newline}")));
            if let Some(end) = fields.missing_comma { edits.push((end..end, ",".into())); }
        }
    }
    // Apply from right to left to leave every unrelated byte untouched.
    edits.sort_by_key(|(range, _)| Reverse(range.start));
    let mut result = source.to_owned();
    for (range, text) in edits { result.replace_range(range, &text); }
    Ok(result.into_bytes())
}

// Rebuilding a list would silently discard data the typed scene rows cannot represent.
fn plain_scenes(value: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PlainScene {
        #[serde(rename = "path")] _path: String,
        #[serde(rename = "guid")] _guid: me_base::AssetGuid,
        #[serde(rename = "enabled", default)] _enabled: bool,
    }
    ron::from_str::<Option<Vec<PlainScene>>>(value).is_ok() || ron::from_str::<Vec<PlainScene>>(value).is_ok()
}

type ScanResult<T> = std::result::Result<T, &'static str>;

struct ValueSpan { range: Range<usize>, comment: bool }

#[derive(Default)]
struct Fields {
    startup_scene: Option<ValueSpan>,
    scenes: Option<ValueSpan>,
    close: usize,
    missing_comma: Option<usize>,
}

fn top_level_fields(source: &str) -> ScanResult<Fields> {
    let mut scan = Scanner { bytes: source.as_bytes(), pos: source.len() - source.trim_start_matches('\u{feff}').len() };
    scan.trivia()?;
    while scan.tail().starts_with(b"#![") {
        scan.pos += 3;
        scan.value(b']')?;
        scan.take(b']')?;
        scan.trivia()?;
    }
    if scan.peek() != Some(b'(') {
        scan.identifier()?;
        scan.trivia()?;
    }
    scan.take(b'(')?;
    let mut fields = Fields::default();
    loop {
        scan.trivia()?;
        if scan.peek() == Some(b')') { break; }
        let key = &source[scan.identifier()?];
        let key = key.strip_prefix("r#").unwrap_or(key);
        scan.trivia()?;
        scan.take(b':')?;
        let value = scan.value(b')')?;
        let end = value.range.end;
        let target = match key { "startup_scene" => Some(&mut fields.startup_scene), "scenes" => Some(&mut fields.scenes), _ => None };
        if let Some(target) = target && target.replace(value).is_some() { return Err(UNSUPPORTED); }
        match scan.peek() {
            Some(b',') => { scan.pos += 1; }
            Some(b')') => { fields.missing_comma = Some(end); break; }
            _ => return Err(UNSUPPORTED),
        }
    }
    fields.close = scan.pos;
    scan.take(b')')?;
    scan.trivia()?;
    if scan.peek().is_some() { return Err(UNSUPPORTED); }
    Ok(fields)
}

struct Scanner<'a> { bytes: &'a [u8], pos: usize }

impl Scanner<'_> {
    fn tail(&self) -> &[u8] { &self.bytes[self.pos..] }
    fn peek(&self) -> Option<u8> { self.tail().first().copied() }

    fn take(&mut self, expected: u8) -> ScanResult<()> {
        if self.peek() != Some(expected) { return Err(UNSUPPORTED); }
        self.pos += 1;
        Ok(())
    }

    fn identifier(&mut self) -> ScanResult<Range<usize>> {
        let start = self.pos;
        if self.tail().starts_with(b"r#") { self.pos += 2; }
        let body = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80) { self.pos += 1; }
        if self.pos == body { return Err(UNSUPPORTED); }
        Ok(start..self.pos)
    }

    fn trivia(&mut self) -> ScanResult<Option<usize>> {
        let mut comment = None;
        loop {
            if self.peek().is_some_and(|b| b.is_ascii_whitespace()) { self.pos += 1; }
            else if self.tail().starts_with(b"//") {
                comment.get_or_insert(self.pos);
                while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') { self.pos += 1; }
            } else if self.tail().starts_with(b"/*") {
                comment.get_or_insert(self.pos);
                self.pos += 2;
                let mut depth = 1;
                while depth > 0 {
                    if self.tail().starts_with(b"/*") { depth += 1; self.pos += 2; }
                    else if self.tail().starts_with(b"*/") { depth -= 1; self.pos += 2; }
                    else if self.peek().is_some() { self.pos += 1; }
                    else { return Err(UNSUPPORTED); }
                }
            } else { return Ok(comment); }
        }
    }

    fn quoted(&mut self, quote: u8) -> ScanResult<()> {
        self.pos += 1;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == quote { return Ok(()); }
            if byte == b'\\' {
                if self.peek().is_none() { break; }
                self.pos += 1;
            }
        }
        Err(UNSUPPORTED)
    }

    fn raw_string(&mut self) -> ScanResult<bool> {
        if self.peek() != Some(b'r') { return Ok(false); }
        let hashes = self.tail()[1..].iter().take_while(|&&b| b == b'#').count();
        if self.tail().get(hashes + 1) != Some(&b'"') { return Ok(false); }
        self.pos += hashes + 2;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == b'"' && self.tail().get(..hashes).is_some_and(|suffix| suffix.iter().all(|&b| b == b'#')) {
                self.pos += hashes;
                return Ok(true);
            }
        }
        Err(UNSUPPORTED)
    }

    fn value(&mut self, close: u8) -> ScanResult<ValueSpan> {
        self.trivia()?;
        let start = self.pos;
        let mut end = start;
        let mut comment = None;
        let mut stack = Vec::new();
        loop {
            comment = comment.or(self.trivia()?);
            let Some(byte) = self.peek() else { return Err(UNSUPPORTED); };
            if stack.is_empty() && (byte == close || byte == b',') { break; }
            if !self.raw_string()? {
                match byte {
                    b'"' | b'\'' => { self.quoted(byte)?; end = self.pos; continue; }
                    b'(' => stack.push(b')'),
                    b'[' => stack.push(b']'),
                    b'{' => stack.push(b'}'),
                    b')' | b']' | b'}' if stack.pop() != Some(byte) => return Err(UNSUPPORTED),
                    _ => {},
                }
                self.pos += 1;
            }
            end = self.pos;
        }
        if start == end { return Err(UNSUPPORTED); }
        Ok(ValueSpan { range: start..end, comment: comment.is_some_and(|position| position < end) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str) -> ProjectSceneEntry {
        ProjectSceneEntry { guid: me_base::AssetGuid::from_hash(path.as_bytes()), path: path.into(), enabled: true }
    }

    fn revise(source: &[u8], scenes: Vec<ProjectSceneEntry>) -> std::result::Result<Vec<u8>, String> {
        let original = ProjectManifest::from_ron_bytes(source).unwrap();
        let mut next = original.clone();
        next.scenes = Some(scenes);
        next.sync_scene_startup();
        edit_scene_fields(source, &original, &next)
    }

    #[test]
    fn inserts_absent_scenes_and_keeps_utf8_bom_crlf_nested_fields_and_comments() {
        let prefix = "\u{feff}/* 项目 /* nested block */ comment */\r\n(\r\n  name: \"场景项目\",\r\n  engine_version: \"1.0.0\",\r\n";
        let extension = r###"  extension: (startup_scene: "nested", scenes: [r#"//, ) " abc /*"#, "escaped \" )"])"###;
        let source = format!("{prefix}{extension},\r\n  startup_scene: /* ensure this stays */ \"Old.mscene.ron\" // trailing\r\n) // end\r\n");
        let target = row("assets/关卡.mscene.ron");
        let next = String::from_utf8(revise(source.as_bytes(), vec![target.clone()]).unwrap()).unwrap();
        assert!(next.starts_with(prefix));
        assert!(next.contains(extension));
        assert!(next.contains("startup_scene: /* ensure this stays */ \"assets/关卡.mscene.ron\", // trailing\r\n"));
        assert!(next.ends_with(") // end\r\n"));
        assert!(!next.replace("\r\n", "").contains('\n'));
        let parsed = ProjectManifest::from_ron_bytes(next.as_bytes()).unwrap();
        assert_eq!(parsed.startup_scene, target.path);
        assert_eq!(parsed.scenes, Some(vec![target]));
    }

    #[test]
    fn refuses_to_discard_internal_scene_annotations_or_extension_fields() {
        let old = row("Old.mscene.ron");
        let new = row("New.mscene.ron");
        let guid = ron::to_string(&old.guid).unwrap();
        for extra in [", /* author note */ enabled: true", ", build_hint: (label: \"kept\")"] {
            let source = format!("(name: \"Fixture\", engine_version: \"1.0.0\", startup_scene: \"Old.mscene.ron\", scenes: Some([(guid: {guid}, path: \"Old.mscene.ron\"{extra})]))");
            assert_eq!(revise(source.as_bytes(), vec![new.clone()]).unwrap_err(), ANNOTATED);
            assert_eq!(revise(source.as_bytes(), vec![old.clone()]).unwrap(), source.as_bytes());
        }
    }

    #[test]
    fn build_scene_save_retains_unrelated_bytes_and_rejects_external_changes_or_deletion() {
        let stage = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let file = stage.path().join(PROJECT_FILE);
        let old = b"(name: \"Fixture\", engine_version: \"1.0.0\", startup_scene: \"Old.mscene.ron\", extension: (keep: true),) // original";
        fs::write(&file, old).unwrap();
        let rows = [row("New.mscene.ron")];
        let saved = Project::save_build_scene_list(stage.path(), old, &rows).unwrap();
        assert_eq!(fs::read(&file).unwrap(), saved);
        assert!(std::str::from_utf8(&saved).unwrap().contains("extension: (keep: true),"));
        let backup = stage.path().join("tmp/docs-artifacts/builds/meproject.ron.bak");
        assert_eq!(fs::read(&backup).unwrap(), old);
        fs::write(&file, b"external edit").unwrap();
        assert_eq!(Project::save_build_scene_list(stage.path(), &saved, &rows).unwrap_err().code, "ManifestChanged");
        assert_eq!(fs::read(&file).unwrap(), b"external edit");
        fs::remove_file(&file).unwrap();
        assert_eq!(Project::save_build_scene_list(stage.path(), &saved, &rows).unwrap_err().code, "ManifestChanged");
        assert!(!file.exists());
        assert_eq!(fs::read(backup).unwrap(), old);
    }
}
