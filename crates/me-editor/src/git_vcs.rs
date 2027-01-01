//! Non-blocking Git Version Control backend for the native editor.

use crate::theme_ext::pk;
use me_project::relative_path;
use std::cell::Cell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

const MAX_DIFF_BYTES: usize = 8 * 1024;
pub(crate) const MAX_COMMIT_MSG_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitFileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

impl GitFileStatus {
    pub(crate) fn badge_label(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "?",
            Self::Conflicted => "!",
        }
    }

    pub(crate) fn badge_color(self) -> [f32; 4] {
        match self {
            Self::Modified => pk::WARN,
            Self::Added => pk::OK,
            Self::Deleted | Self::Conflicted => pk::ERR,
            Self::Renamed => pk::ACCENT,
            Self::Untracked => [0.35, 0.80, 0.92, 1.0],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitEntry {
    pub(crate) path: String,
    pub(crate) index_status: Option<GitFileStatus>,
    pub(crate) worktree_status: Option<GitFileStatus>,
}

impl GitEntry {
    pub(crate) fn is_staged(&self) -> bool {
        self.index_status.is_some()
    }

    pub(crate) fn is_unstaged(&self) -> bool {
        self.worktree_status.is_some()
    }

    pub(crate) fn primary_status(&self) -> GitFileStatus {
        if self.index_status == Some(GitFileStatus::Conflicted)
            || self.worktree_status == Some(GitFileStatus::Conflicted)
        {
            return GitFileStatus::Conflicted;
        }
        self.worktree_status
            .or(self.index_status)
            .unwrap_or(GitFileStatus::Modified)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GitStatusSnapshot {
    pub(crate) is_repo: bool,
    #[cfg(test)]
    pub(crate) repo_prefix: String,
    pub(crate) branch: String,
    pub(crate) ahead: u32,
    pub(crate) behind: u32,
    pub(crate) entries: Vec<GitEntry>,
    pub(crate) by_rel_path: HashMap<String, GitFileStatus>,
    pub(crate) error: Option<String>,
    pub(crate) revision: u64,
}

fn normalize_rel(path: &str) -> String {
    let mut s = path.replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_owned();
    }
    s
}

fn parse_status_char(c: u8) -> Option<GitFileStatus> {
    match c {
        b'M' | b'T' => Some(GitFileStatus::Modified),
        b'A' => Some(GitFileStatus::Added),
        b'D' => Some(GitFileStatus::Deleted),
        b'R' | b'C' => Some(GitFileStatus::Renamed),
        b'?' => Some(GitFileStatus::Untracked),
        b'U' => Some(GitFileStatus::Conflicted),
        _ => None,
    }
}

fn parse_branch_header(header: &str) -> (String, u32, u32) {
    let rest = header.strip_prefix("## ").unwrap_or(header).trim();
    if let Some(unborn) = rest.strip_prefix("No commits yet on ") {
        return (unborn.trim().to_owned(), 0, 0);
    }
    if let Some(unborn) = rest.strip_prefix("Initial commit on ") {
        return (unborn.trim().to_owned(), 0, 0);
    }
    let (name_part, bracket_part) = match rest.find(" [") {
        Some(idx) => (&rest[..idx], Some(&rest[idx + 2..])),
        None => (rest, None),
    };
    let branch = name_part
        .split("...")
        .next()
        .unwrap_or(name_part)
        .trim()
        .to_owned();
    let mut ahead = 0u32;
    let mut behind = 0u32;
    if let Some(bracket) = bracket_part {
        let inner = bracket.trim_end_matches(']');
        for tok in inner.split(',') {
            let tok = tok.trim();
            if let Some(n) = tok.strip_prefix("ahead ") {
                ahead = n.trim().parse().unwrap_or(0);
            } else if let Some(n) = tok.strip_prefix("behind ") {
                behind = n.trim().parse().unwrap_or(0);
            }
        }
    }
    (branch, ahead, behind)
}

fn normalize_prefix(prefix: &str) -> String {
    let mut norm = normalize_rel(prefix);
    while norm.ends_with('/') {
        norm.pop();
    }
    if !norm.is_empty() {
        norm.push('/');
    }
    norm
}

/// Parse `git status --porcelain=v1 -z -b` raw bytes into a normalized snapshot.
#[cfg(test)]
pub(crate) fn parse_porcelain_z(bytes: &[u8]) -> GitStatusSnapshot {
    parse_porcelain_z_with_prefix(bytes, "")
}

/// Parse porcelain-z output, stripping `repo_prefix` and skipping paths outside it.
pub(crate) fn parse_porcelain_z_with_prefix(bytes: &[u8], repo_prefix: &str) -> GitStatusSnapshot {
    let prefix = normalize_prefix(repo_prefix);
    let mut snap = GitStatusSnapshot {
        is_repo: true,
        #[cfg(test)]
        repo_prefix: prefix.clone(),
        ..Default::default()
    };
    let mut parts = bytes.split(|&b| b == 0);
    while let Some(raw) = parts.next() {
        if raw.is_empty() {
            continue;
        }
        let line = String::from_utf8_lossy(raw);
        if line.starts_with("## ") {
            let (branch, ahead, behind) = parse_branch_header(&line);
            snap.branch = branch;
            snap.ahead = ahead;
            snap.behind = behind;
            continue;
        }
        if raw.len() < 4 || raw[2] != b' ' {
            continue;
        }
        let x = raw[0];
        let y = raw[1];
        let raw_path = normalize_rel(&String::from_utf8_lossy(&raw[3..]));
        // Rename/copy entries carry the old path as the next NUL-terminated field.
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            let _ = parts.next();
        }
        let path_str = if prefix.is_empty() {
            raw_path
        } else if let Some(stripped) = raw_path.strip_prefix(&prefix) {
            stripped.to_owned()
        } else {
            continue;
        };
        let (index_status, worktree_status) = if x == b'?' && y == b'?' {
            (None, Some(GitFileStatus::Untracked))
        } else if x == b'!' && y == b'!' {
            continue;
        } else if x == b'U'
            || y == b'U'
            || (x == b'D' && y == b'D')
            || (x == b'A' && y == b'A')
        {
            (Some(GitFileStatus::Conflicted), Some(GitFileStatus::Conflicted))
        } else {
            (parse_status_char(x), parse_status_char(y))
        };
        let entry = GitEntry {
            path: path_str.clone(),
            index_status,
            worktree_status,
        };
        snap.by_rel_path.insert(path_str, entry.primary_status());
        snap.entries.push(entry);
    }
    snap
}

fn git_cmd(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.arg("--literal-pathspecs")
        .arg("-C")
        .arg(root)
        .arg("-c")
        .arg("core.quotepath=false");
    cmd
}

fn run_status(root: &Path) -> GitStatusSnapshot {
    let rev_out = git_cmd(root)
        .args(["rev-parse", "--show-toplevel", "--show-prefix"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    let repo_prefix = match rev_out {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut lines = text.lines();
            let _toplevel = lines.next();
            normalize_prefix(lines.next().unwrap_or("").trim())
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let not_repo = stderr.contains("not a git repository");
            return GitStatusSnapshot {
                is_repo: false,
                error: if not_repo { None } else { Some(stderr) },
                ..Default::default()
            };
        }
        Err(err) => {
            return GitStatusSnapshot {
                is_repo: false,
                error: Some(format!("git unavailable: {err}")),
                ..Default::default()
            };
        }
    };
    let output = git_cmd(root)
        .args(["status", "--porcelain=v1", "-z", "-b", "-uall"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    match output {
        Ok(out) if out.status.success() => parse_porcelain_z_with_prefix(&out.stdout, &repo_prefix),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let not_repo = stderr.contains("not a git repository");
            GitStatusSnapshot {
                is_repo: false,
                error: if not_repo { None } else { Some(stderr) },
                ..Default::default()
            }
        }
        Err(err) => GitStatusSnapshot {
            is_repo: false,
            error: Some(format!("git unavailable: {err}")),
            ..Default::default()
        },
    }
}

fn run_git_bounded(root: &Path, args: &[&str], max_bytes: usize) -> Result<String, String> {
    let mut child = git_cmd(root)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("git diff failed: {e}"))?;
    let mut buf = Vec::new();
    let mut truncated = false;
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take((max_bytes + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("git diff read failed: {e}"))?;
        if buf.len() > max_bytes {
            buf.truncate(max_bytes);
            truncated = true;
            let _ = child.kill();
        }
    }
    let _ = child.wait();
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        text.push_str("\n… (truncated)");
    }
    Ok(text)
}

fn validate_git_rel(rel: &str) -> Result<String, String> {
    let norm = normalize_rel(rel);
    if norm.is_empty() || norm.contains('\0') {
        return Err("Invalid empty path.".into());
    }
    let checked = relative_path(Path::new(&norm)).map_err(|e| format!("Invalid path: {e}"))?;
    Ok(checked.to_string_lossy().replace('\\', "/"))
}

fn truncate_utf8(mut text: String, max_bytes: usize) -> String {
    if text.len() > max_bytes {
        let mut end = max_bytes;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n… (truncated)");
    }
    text
}

struct RefreshJob {
    project_root: PathBuf,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<GitStatusSnapshot>,
}

#[derive(Default)]
pub(crate) struct GitVcsManager {
    pub(crate) snapshot: GitStatusSnapshot,
    pub(crate) commit_message: String,
    pub(crate) selected_diff_path: Option<String>,
    pub(crate) diff_preview: String,
    pub(crate) status_message: String,
    pub(crate) scroll: Cell<f32>,
    pub(crate) scroll_max: Cell<f32>,
    job: Option<RefreshJob>,
    next_revision: u64,
}

impl GitVcsManager {
    pub(crate) fn running(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn request_refresh(&mut self, project_root: PathBuf) {
        if let Some(prev) = self.job.take() {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        if !project_root.exists() {
            self.snapshot = GitStatusSnapshot::default();
            return;
        }
        let job_root = project_root.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("me-git-status".into())
            .spawn(move || {
                if worker_cancel.load(Ordering::Relaxed) {
                    return;
                }
                let snap = run_status(&project_root);
                if !worker_cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(snap);
                }
            })
            .ok();
        self.job = Some(RefreshJob { project_root: job_root, cancel, rx });
    }

    pub(crate) fn poll(&mut self, current_project_root: &Path) -> bool {
        if !current_project_root.exists() {
            if let Some(prev) = self.job.take() {
                prev.cancel.store(true, Ordering::Relaxed);
            }
            let changed = self.snapshot.is_repo
                || !self.snapshot.entries.is_empty()
                || self.snapshot.error.is_some();
            if changed {
                self.snapshot = GitStatusSnapshot::default();
            }
            return changed;
        }
        let Some(job) = &self.job else { return false };
        match job.rx.try_recv() {
            Ok(mut snap) => {
                let matches = job.project_root == current_project_root;
                self.job = None;
                if !matches {
                    return false;
                }
                self.next_revision = self.next_revision.wrapping_add(1);
                snap.revision = self.next_revision;
                self.snapshot = snap;
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                false
            }
        }
    }

    pub(crate) fn refresh_sync(&mut self, project_root: &Path) {
        if let Some(prev) = self.job.take() {
            prev.cancel.store(true, Ordering::Relaxed);
        }
        let mut snap = run_status(project_root);
        self.next_revision = self.next_revision.wrapping_add(1);
        snap.revision = self.next_revision;
        self.snapshot = snap;
    }

    pub(crate) fn status_for_rel(&self, rel: &str) -> Option<GitFileStatus> {
        if !self.snapshot.is_repo {
            return None;
        }
        let norm = normalize_rel(rel);
        self.snapshot.by_rel_path.get(&norm).copied()
    }

    pub(crate) fn stage_file(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let clean = validate_git_rel(rel)?;
        let out = git_cmd(root)
            .args(["add", "--", &clean])
            .output()
            .map_err(|e| format!("git add failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        self.refresh_sync(root);
        let msg = format!("Staged {clean}");
        self.status_message = msg.clone();
        Ok(msg)
    }

    pub(crate) fn stage_all(&mut self, root: &Path) -> Result<String, String> {
        let out = git_cmd(root)
            .args(["add", "-A", "--", "."])
            .output()
            .map_err(|e| format!("git add -A failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        self.refresh_sync(root);
        let msg = "Staged all changes".to_owned();
        self.status_message = msg.clone();
        Ok(msg)
    }

    pub(crate) fn unstage_file(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let clean = validate_git_rel(rel)?;
        let out = git_cmd(root)
            .args(["reset", "HEAD", "--", &clean])
            .output()
            .map_err(|e| format!("git reset failed: {e}"))?;
        if !out.status.success() {
            // Unborn HEAD (no commits yet): fall back to `git rm --cached -- <rel>`.
            let fallback = git_cmd(root)
                .args(["rm", "--cached", "--", &clean])
                .output()
                .map_err(|e| format!("git rm --cached failed: {e}"))?;
            if !fallback.status.success() {
                return Err(String::from_utf8_lossy(&fallback.stderr).trim().to_owned());
            }
        }
        self.refresh_sync(root);
        let msg = format!("Unstaged {clean}");
        self.status_message = msg.clone();
        Ok(msg)
    }

    pub(crate) fn diff_summary(&mut self, root: &Path, rel: &str, staged: bool) -> Result<String, String> {
        let clean = validate_git_rel(rel)?;
        let (stat_args, diff_args): (&[&str], &[&str]) = if staged {
            (&["diff", "--cached", "--stat", "--", &clean], &["diff", "--cached", "--", &clean])
        } else {
            (&["diff", "--stat", "--", &clean], &["diff", "--", &clean])
        };
        let stat_s = run_git_bounded(root, stat_args, MAX_DIFF_BYTES / 2)?;
        let patch_s = run_git_bounded(root, diff_args, MAX_DIFF_BYTES)?;
        let mut combined = String::new();
        if !stat_s.trim().is_empty() || !patch_s.trim().is_empty() {
            combined.push_str(if staged { "=== Staged ===\n" } else { "=== Unstaged ===\n" });
            combined.push_str(&stat_s);
            combined.push('\n');
            combined.push_str(&patch_s);
        } else {
            combined = format!("No textual diff for {clean}");
        }
        let preview = truncate_utf8(combined, MAX_DIFF_BYTES);
        self.selected_diff_path = Some(clean);
        self.diff_preview = preview.clone();
        Ok(preview)
    }

    pub(crate) fn commit(&mut self, root: &Path, message: &str) -> Result<String, String> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Err("Commit message cannot be empty.".into());
        }
        if trimmed.len() > MAX_COMMIT_MSG_BYTES {
            return Err("Commit message exceeds 2048 bytes.".into());
        }
        let mut child = git_cmd(root)
            .args(["commit", "-F", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("git commit failed to start: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(trimmed.as_bytes())
                .map_err(|e| format!("Failed writing commit message: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("git commit wait failed: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let msg = if err.is_empty() {
                String::from_utf8_lossy(&out.stdout).trim().to_owned()
            } else {
                err
            };
            return Err(msg);
        }
        self.commit_message.clear();
        self.selected_diff_path = None;
        self.diff_preview.clear();
        self.refresh_sync(root);
        let summary = String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("Committed.")
            .to_owned();
        self.status_message = summary.clone();
        Ok(summary)
    }
}
