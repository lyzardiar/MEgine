//! Scoped project file host (`MEExt`) and declarative widget parser/renderer for Extension API v2.

use super::single_line;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_project::{ProjectError, atomic_bytes_checked, open_plain_file, pin_plain_directory, relative_path, same_open_file};
use me_script::editor_extension::EditorExtensionHost;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(crate) const MAX_PROJECT_IO_BYTES: usize = 256 * 1024;
pub(crate) const MAX_EXT_WIDGETS: usize = 64;
const FORBIDDEN_WRITE_EXTS: &[&str] = &[
    "exe", "dll", "bat", "cmd", "ps1", "sh", "com", "msi",
    "vbs", "vbe", "js", "jse", "mjs", "cjs", "ts", "tsx",
    "wsf", "wsh", "hta", "scr", "pif", "lnk", "reg", "msc", "py",
];

/// Capability-gated host exposing read/write access to scoped project paths only.
pub(crate) struct ScopedProjectHost {
    project_root: PathBuf,
    allow_read: bool,
    allow_write: bool,
}

impl ScopedProjectHost {
    pub(crate) fn new(project_root: PathBuf, allow_read: bool, allow_write: bool) -> Self {
        Self { project_root, allow_read, allow_write }
    }

    fn validate_scoped_rel(rel_path: &str, write: bool) -> Result<(PathBuf, String), String> {
        if rel_path.is_empty() || rel_path.contains('\0') {
            return Err("Invalid project relative path.".into());
        }
        if rel_path.starts_with('/') || rel_path.starts_with('\\') || rel_path.contains(':') {
            return Err("Absolute or drive-qualified paths are forbidden.".into());
        }
        let norm_str = rel_path.replace('\\', "/");
        let parsed = relative_path(Path::new(&norm_str)).map_err(|e| format!("Invalid relative path: {e}"))?;
        let clean = parsed.to_string_lossy().replace('\\', "/");
        if write {
            if !clean.starts_with("assets/") {
                return Err("project.write is restricted to files under assets/.".into());
            }
            if clean.to_ascii_lowercase().ends_with(".meta") {
                return Err("Extensions cannot write .meta sidecar files.".into());
            }
            if let Some(ext) = parsed.extension().and_then(|e| e.to_str())
                && FORBIDDEN_WRITE_EXTS.contains(&ext.to_ascii_lowercase().as_str())
            {
                return Err(format!("Extensions cannot write executable .{ext} files."));
            }
        } else if !clean.starts_with("assets/") && !clean.starts_with("ProjectSettings/") {
            return Err("project.read is restricted to assets/ and ProjectSettings/.".into());
        }
        Ok((parsed, clean))
    }

    fn reject_reparse(path: &Path) -> Result<(), String> {
        let meta = fs::symlink_metadata(path).map_err(|e| format!("Cannot inspect path: {e}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!("Symlink paths are forbidden: {}", path.display()));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x0400 != 0 {
                return Err(format!("Reparse points are forbidden: {}", path.display()));
            }
        }
        Ok(())
    }

    fn reject_symlink_chain(root: &Path, rel: &Path) -> Result<(), String> {
        match fs::symlink_metadata(root) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!("Symlink project root is forbidden: {}", root.display()));
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x0400 != 0 {
                        return Err(format!("Reparse point project root is forbidden: {}", root.display()));
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("Cannot inspect project root: {e}")),
        }
        let mut cursor = root.to_path_buf();
        for component in rel.components() {
            cursor.push(component);
            match fs::symlink_metadata(&cursor) {
                Ok(_) => Self::reject_reparse(&cursor)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(format!("Cannot inspect path: {e}")),
            }
        }
        Ok(())
    }

    fn pin_chain(root: &Path, rel: &Path) -> Result<Vec<(PathBuf, fs::File)>, String> {
        Self::reject_reparse(root)?;
        let mut pinned = vec![(
            root.to_path_buf(),
            pin_plain_directory(root).map_err(|e| format!("Cannot pin project root: {e}"))?,
        )];
        let mut cursor = root.to_path_buf();
        if let Some(parent_rel) = rel.parent() {
            for component in parent_rel.components() {
                cursor.push(component);
                Self::reject_reparse(&cursor)?;
                let handle = pin_plain_directory(&cursor)
                    .map_err(|e| format!("Cannot pin directory {}: {e}", cursor.display()))?;
                pinned.push((cursor.clone(), handle));
            }
        }
        Ok(pinned)
    }
}

impl EditorExtensionHost for ScopedProjectHost {
    fn read_project_file(&mut self, rel_path: &str) -> Result<String, String> {
        if !self.allow_read {
            return Err("project.read permission not granted".into());
        }
        let (parsed, _) = Self::validate_scoped_rel(rel_path, false)?;
        Self::reject_symlink_chain(&self.project_root, &parsed)?;
        let full = self.project_root.join(&parsed);
        let mut file = open_plain_file(&full, false, false).map_err(|e| format!("Cannot open file: {e}"))?;
        let meta = file.metadata().map_err(|e| format!("Cannot stat file: {e}"))?;
        if !meta.is_file() {
            return Err("Target path is not a regular file.".into());
        }
        if meta.len() > MAX_PROJECT_IO_BYTES as u64 {
            return Err("File exceeds 256 KiB extension read limit.".into());
        }
        let mut buf = Vec::new();
        (&mut file)
            .take((MAX_PROJECT_IO_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Cannot read file: {e}"))?;
        if buf.len() > MAX_PROJECT_IO_BYTES {
            return Err("File exceeds 256 KiB extension read limit.".into());
        }
        String::from_utf8(buf).map_err(|_| "File is not valid UTF-8.".into())
    }

    fn write_project_file(&mut self, rel_path: &str, content: &str) -> Result<(), String> {
        if !self.allow_write {
            return Err("project.write permission not granted".into());
        }
        if content.len() > MAX_PROJECT_IO_BYTES {
            return Err("Write payload exceeds 256 KiB extension write limit.".into());
        }
        let (parsed, _) = Self::validate_scoped_rel(rel_path, true)?;
        Self::reject_symlink_chain(&self.project_root, &parsed)?;
        let full = self.project_root.join(&parsed);
        let parent = full.parent().ok_or("Missing parent directory.")?;
        if !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create directory: {e}"))?;
        }
        Self::reject_symlink_chain(&self.project_root, &parsed)?;
        let pinned = Self::pin_chain(&self.project_root, &parsed)?;
        let replace = full.exists();
        if replace {
            let _check = open_plain_file(&full, false, false).map_err(|e| format!("Target file rejected: {e}"))?;
        }
        atomic_bytes_checked(&full, parent, content.as_bytes(), replace, || {
            for (dir_path, handle) in &pinned {
                Self::reject_reparse(dir_path)
                    .map_err(|e| ProjectError::at("ExtensionWritePathChanged", &full, e))?;
                let current = pin_plain_directory(dir_path)
                    .map_err(|e| ProjectError::at("ExtensionWritePathChanged", &full, e))?;
                if !same_open_file(handle, &current)
                    .map_err(|e| ProjectError::at("ExtensionWritePathChanged", &full, e))?
                {
                    return Err(ProjectError::at(
                        "ExtensionWritePathChanged",
                        &full,
                        "directory changed during extension write",
                    ));
                }
            }
            Ok(())
        })
        .map_err(|e| format!("Atomic write failed: {e}"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExtUiWidget {
    Label { text: String },
    Badge { text: String, tone: String },
    Button { id: String, label: String },
    Kv { key: String, value: String },
    Separator,
}

pub(super) fn clamp_text(text: &str, max_chars: usize) -> String {
    single_line(text).chars().take(max_chars).collect()
}

pub(crate) fn parse_widgets(raw_json: &str) -> Result<Vec<ExtUiWidget>, String> {
    let value: Value = serde_json::from_str(raw_json).map_err(|e| format!("Invalid widget JSON: {e}"))?;
    let list = if let Some(arr) = value.as_array() {
        arr
    } else if let Some(arr) = value.get("widgets").and_then(Value::as_array) {
        arr
    } else {
        return Err("Expected JSON array or object with \"widgets\" array.".into());
    };
    let mut out = Vec::with_capacity(list.len().min(MAX_EXT_WIDGETS));
    for item in list.iter().take(MAX_EXT_WIDGETS) {
        let Some(obj) = item.as_object() else { continue };
        match obj.get("type").and_then(Value::as_str).unwrap_or("") {
            "label" => {
                let text = obj.get("text").and_then(Value::as_str).unwrap_or("");
                out.push(ExtUiWidget::Label { text: clamp_text(text, 240) });
            }
            "badge" => {
                let text = obj.get("text").and_then(Value::as_str).unwrap_or("");
                let tone = match obj.get("tone").and_then(Value::as_str).unwrap_or("info") {
                    "ok" => "ok",
                    "warn" => "warn",
                    "err" => "err",
                    _ => "info",
                };
                out.push(ExtUiWidget::Badge { text: clamp_text(text, 64), tone: tone.to_owned() });
            }
            "button" => {
                let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
                if id.is_empty() || id.len() > 48 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                    continue;
                }
                let label = obj.get("label").and_then(Value::as_str).unwrap_or(id);
                out.push(ExtUiWidget::Button { id: id.to_owned(), label: clamp_text(label, 64) });
            }
            "kv" => {
                let key = obj.get("key").and_then(Value::as_str).unwrap_or("");
                let val = obj.get("value").and_then(Value::as_str).unwrap_or("");
                out.push(ExtUiWidget::Kv { key: clamp_text(key, 64), value: clamp_text(val, 200) });
            }
            "separator" => out.push(ExtUiWidget::Separator),
            _ => {}
        }
    }
    Ok(out)
}

pub(super) fn render_widgets(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    prefix: &str,
    btn_prefix: Option<&str>,
    widgets: &[ExtUiWidget],
) {
    for (i, widget) in widgets.iter().enumerate() {
        match widget {
            ExtUiWidget::Label { text } => {
                let node = kit::text(tree, format!("{prefix}::lbl_{i}"), text, 11.5, pk::TEXT, FontKind::Sans, None);
                tree.add_child(parent, node);
            }
            ExtUiWidget::Badge { text, tone } => {
                let color = match tone.as_str() {
                    "ok" => pk::OK,
                    "warn" => pk::WARN,
                    "err" => pk::ERR,
                    _ => pk::ACCENT,
                };
                let row = kit::row(tree, format!("{prefix}::bdg_row_{i}"), 20.0, 4.0, [0.0, 0.0]);
                let pill = tree.spawn(
                    format!("{prefix}::bdg_{i}"),
                    WidgetKind::Label { text: text.clone(), font_size: 10.0 },
                    UiStyle {
                        height: Some(18.0),
                        pad: Some([6.0, 0.0, 6.0, 0.0]),
                        corner_radius: 4.0,
                        fill_color: [color[0] * 0.25, color[1] * 0.25, color[2] * 0.25, 1.0],
                        border_width: 1.0,
                        border_color: color,
                        text_color: color,
                        text_align: TextAlign::Center,
                        font: FontKind::SansSemibold,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                tree.add_child(row, pill);
                tree.add_child(parent, row);
            }
            ExtUiWidget::Button { id, label } => {
                let cmd_id = btn_prefix.map_or_else(|| format!("{prefix}::btn_{id}"), |p| format!("{p}::{id}"));
                let btn = kit::text_btn(tree, state, &cmd_id, None, label, false, 22.0, true, false, pk::HI);
                tree.add_child(parent, btn);
            }
            ExtUiWidget::Kv { key, value } => {
                let row = kit::row(tree, format!("{prefix}::kv_{i}"), 18.0, 8.0, [0.0, 0.0]);
                let k = kit::text(tree, format!("{prefix}::kvk_{i}"), key, 11.0, pk::MUTED, FontKind::Sans, Some(104.0));
                let v = kit::text_grow(tree, format!("{prefix}::kvv_{i}"), value, 11.0, pk::TEXT, FontKind::Mono);
                tree.add_child(row, k);
                tree.add_child(row, v);
                tree.add_child(parent, row);
            }
            ExtUiWidget::Separator => {
                let sep = kit::hline(tree, format!("{prefix}::sep_{i}"));
                tree.add_child(parent, sep);
            }
        }
    }
}
