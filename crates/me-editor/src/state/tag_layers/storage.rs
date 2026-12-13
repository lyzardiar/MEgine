//! Only the editor needs names. Scene tags, layer indices and camera masks remain authoritative.
use super::{UNITY_LAYERS, UNITY_TAGS};
use me_project::{ProjectError, atomic_ron_checked, open_plain_file, pin_plain_directory};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::{ErrorKind, Read}, path::Path};

pub(super) const FIRST: u8 = 9;
pub(super) const LAST: u8 = 31;
pub(super) const PATH: &str = "ProjectSettings/TagManager.ron";
const LIMIT: u64 = 128 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Names {
    schema_version: u32,
    pub tags: Vec<String>,
    // List, not map. A duplicate slot must fail validation, never last-write-wins.
    pub layers: Vec<(u8, String)>,
}

impl Default for Names {
    fn default() -> Self { Self { schema_version: 1, tags: Vec::new(), layers: Vec::new() } }
}

impl Names {
    pub fn layer(&self, slot: u8) -> Option<&str> {
        self.layers.iter().find(|(index, _)| *index == slot).map(|(_, name)| name.as_str())
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 { return Err("Unsupported TagManager version".into()); }
        if self.tags.len() > 64 { return Err("Up to 64 project tags are supported".into()); }
        let mut tags: HashSet<_> = UNITY_TAGS.iter().map(|name| name.to_lowercase()).collect();
        let mut layers: HashSet<_> = UNITY_LAYERS.iter().map(|(_, name)| name.to_lowercase()).collect();
        let mut slots = HashSet::new();
        for tag in &self.tags { check_name(&mut tags, tag)?; }
        for (slot, layer) in &self.layers {
            if !(FIRST..=LAST).contains(slot) || !slots.insert(*slot) {
                return Err("Each user layer must have a unique slot from 9 to 31".into());
            }
            check_name(&mut layers, layer)?;
        }
        Ok(())
    }

    pub fn load(root: &Path) -> Result<(Self, Option<Vec<u8>>), String> {
        let Some(bytes) = read(root)? else { return Ok((Self::default(), None)); };
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let names: Self = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        names.validate()?;
        Ok((names, Some(bytes)))
    }

    pub fn save(&self, root: &Path, expected: Option<&[u8]>) -> Result<Vec<u8>, String> {
        self.validate()?;
        let _root = pin_plain_directory(root).map_err(|e| e.to_string())?;
        let dir = root.join("ProjectSettings");
        if let Err(e) = fs::create_dir(&dir) && e.kind() != ErrorKind::AlreadyExists { return Err(e.to_string()); }
        let _dir = pin_plain_directory(&dir).map_err(|e| e.to_string())?;
        let path = root.join(PATH);
        atomic_ron_checked(&path, &dir, self, expected.is_some(), || {
            if read(root).map_err(|e| ProjectError::new("ReadTagManager", e))?.as_deref() != expected {
                return Err(ProjectError::new("TagManagerChanged", "File changed on disk. Reload before editing."));
            }
            Ok(())
        }).map_err(|e| e.to_string())
    }
}

fn check_name(used: &mut HashSet<String>, name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name != name.trim() || name.chars().count() > 32
        || name.chars().any(|c| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
    { return Err("Use 1–32 visible characters without leading or trailing spaces".into()); }
    if !used.insert(name.to_lowercase()) { return Err("That name is already in use or reserved".into()); }
    Ok(())
}

fn read(root: &Path) -> Result<Option<Vec<u8>>, String> {
    let _root = pin_plain_directory(root).map_err(|e| e.to_string())?;
    let _dir = match pin_plain_directory(&root.join("ProjectSettings")) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|e| e.to_string())?,
    };
    let file = match open_plain_file(&root.join(PATH), false, false) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|e| e.to_string())?,
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT { return Err("TagManager.ron exceeds 128 KiB".into()); }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_manager_rejects_reserved_duplicate_invalid_and_stale_names() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        let mut names = Names::default();
        for bad in ["", "  ", "player", "MainCamera", "x\n", " x", "bad\u{202e}"] {
            names.tags = vec![bad.into()];
            assert!(names.save(root, None).is_err());
        }
        names.tags = vec!["Quest".into(), "QUEST".into()];
        assert!(names.save(root, None).is_err());
        names.tags.pop();
        for bad in [0, 3, 8, 32, 255] {
            names.layers = vec![(bad, "Quest".into())];
            assert!(names.save(root, None).is_err());
        }
        for pair in [(9, "B"), (10, "A"), (11, "ui")] {
            names.layers = vec![(9, "A".into()), (pair.0, pair.1.into())];
            assert!(names.save(root, None).is_err());
        }
        assert!(!root.join(PATH).exists());
        names.layers = vec![(31, "Quest".into())];
        let expected = names.save(root, None).unwrap();
        assert!(names.save(root, None).is_err());
        assert_eq!(Names::load(root).unwrap().0, names);
        let path = root.join(PATH);
        for bytes in ["(schema_version:2,tags:[],layers:[])", "(schema_version:1,tags:[],layers:[],other:1)", "corrupt"] {
            fs::write(&path, bytes).unwrap();
            assert!(Names::load(root).is_err());
            assert!(names.save(root, Some(&expected)).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
        }
    }

    #[cfg(unix)]
    #[test]
    fn tag_manager_refuses_redirected_project_settings() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let outside = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("ProjectSettings")).unwrap();
        assert!(Names::load(dir.path()).is_err());
        assert!(Names::default().save(dir.path(), None).is_err());
        assert!(!outside.path().join("TagManager.ron").exists());
    }
}
