//! Optional machine-local chat history in the current project's ignored Library.
use me_agent::{AgentMode, AgentSessionStore, ContextAttachment};
use me_project::{DirectoryFileId, ProjectError, directory_file_id, open_plain_file, pin_plain_directory};
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Read}, path::{Path, PathBuf}};

#[cfg(test)]
mod tests;

const DIRECTORY: &str = "Library/EditorChat";
const FILE: &str = "sessions-v1.json";
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    project: DirectoryFileId,
    sessions: Option<AgentSessionStore>,
    #[serde(default)]
    interrupted: bool,
}

pub(super) struct Binding {
    root: PathBuf,
    id: DirectoryFileId,
    revision: Option<blake3::Hash>,
    pub(super) enabled: bool,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn read(directory: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match open_plain_file(&directory.join(FILE), false, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES { return Err(invalid("history exceeds 4 MiB")); }
    Ok(Some(bytes))
}

fn pin(root: &Path, create: bool) -> io::Result<[fs::File; 3]> {
    let project = pin_plain_directory(root)?;
    let child = |path: PathBuf| -> io::Result<fs::File> {
        if create && let Err(e) = fs::create_dir(&path) && e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e);
        }
        pin_plain_directory(&path)
    };
    Ok([project, child(root.join("Library"))?, child(root.join(DIRECTORY))?])
}

pub(super) fn empty_sessions() -> AgentSessionStore {
    let mut store = AgentSessionStore::default();
    store.active_mut().mode = AgentMode::Ask;
    store
}

fn strip_live_context(store: &mut AgentSessionStore) {
    for session in &mut store.sessions {
        session.attachments.clear();
        for turn in &mut session.turns {
            turn.checkpoint_tx_depth = None;
            for call in &mut turn.tool_calls { call.tx_id = None; }
            for attachment in &mut turn.attachments {
                match attachment {
                    ContextAttachment::File { path } => {
                        // A display label is sufficient for a historical turn on any platform.
                        *path = path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
                    }
                    ContextAttachment::Entity { entity_bits, .. } => *entity_bits = 0,
                    _ => {}
                }
            }
        }
    }
}

impl Binding {
    pub(super) fn open(root: &Path) -> io::Result<(Self, Option<AgentSessionStore>)> {
        let id = directory_file_id(root)?;
        let mut binding = Self { root: root.to_owned(), id, revision: None, enabled: false };
        let _pins = match pin(root, false) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((binding, None)),
            other => other?,
        };
        let Some(bytes) = read(&root.join(DIRECTORY))? else { return Ok((binding, None)) };
        let mut record: Archive = serde_json::from_slice(&bytes).map_err(|_| invalid("invalid chat archive"))?;
        if record.version != 1 || record.project != id {
            return Err(invalid("chat archive version or project does not match"));
        }
        if let Some(store) = &mut record.sessions {
            if !store.validate_native_history() { return Err(invalid("invalid chat sessions")); }
            strip_live_context(store);
            if record.interrupted {
                store.active_mut().push_turn(me_agent::TurnRole::System,
                    "The previous request stopped when the editor closed. Review and send it again to continue.", vec![], None);
            }
        }
        binding.revision = Some(blake3::hash(&bytes));
        binding.enabled = record.sessions.is_some();
        Ok((binding, record.sessions))
    }

    pub(super) fn save(&mut self, root: &Path, store: Option<&AgentSessionStore>, running: bool) -> io::Result<()> {
        if root != self.root || directory_file_id(root)? != self.id {
            return Err(invalid("project changed"));
        }
        let mut sessions = store.cloned();
        if let Some(store) = &mut sessions {
            if !store.validate_native_history() { return Err(invalid("invalid chat sessions")); }
            strip_live_context(store);
        }
        let enabled = sessions.is_some();
        let archive = Archive { version: 1, project: self.id, sessions, interrupted: enabled && running };
        let bytes = serde_json::to_vec(&archive).map_err(io::Error::other)?;
        if bytes.len() > MAX_BYTES { return Err(invalid("history exceeds 4 MiB")); }
        let directory = root.join(DIRECTORY);
        let _pins = pin(root, true)?;
        let lock = open_plain_file(&directory.join("writer.lock"), true, true)?;
        lock.try_lock().map_err(|_| io::Error::other("another chat history writer is active"))?;
        let check = || -> io::Result<()> {
            if directory_file_id(root)? != self.id
                || read(&directory)?.as_deref().map(blake3::hash) != self.revision
            {
                return Err(invalid("history changed on disk; reopen to load the current copy"));
            }
            Ok(())
        };
        check()?;
        me_project::atomic_bytes_checked(&directory.join(FILE), &directory, &bytes,
            self.revision.is_some(), || check().map_err(|e| ProjectError::new("ChatHistoryChanged", e.to_string())))
            .map_err(io::Error::other)?;
        self.enabled = enabled;
        self.revision = Some(blake3::hash(&bytes));
        Ok(())
    }
}
