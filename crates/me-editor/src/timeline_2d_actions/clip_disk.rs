//! One disk version owns both the lossy-load warning and permission to remove skipped data.
use super::*;
use me_anim::anim2d::ClipDiagnostic2D;
use std::{fs, io};

const CONFLICT: &str = "Animation Clip changed on disk while open";

pub(super) struct Baseline {
    path: PathBuf,
    hash: blake3::Hash,
    notice: Option<LoadNotice>,
}

pub(crate) struct LoadNotice {
    pub summary: String,
    pub confirmed: bool,
    token: u64,
}

impl LoadNotice {
    fn new(diagnostics: &[ClipDiagnostic2D]) -> Option<Self> {
        if diagnostics.is_empty() { return None; }
        let (mut tracks, mut events) = (0usize, 0usize);
        let (mut track_reason, mut event_reason) = (None, None);
        for diagnostic in diagnostics {
            match diagnostic {
                ClipDiagnostic2D::Track(track) => {
                    tracks += 1;
                    track_reason.get_or_insert(&track.reason);
                }
                ClipDiagnostic2D::Event(event) => {
                    events += event.skipped_count;
                    event_reason.get_or_insert(&event.reason);
                }
            }
        }
        // Put both counts before the reasons so they stay visible in narrow panels.
        let summary = match (track_reason, event_reason) {
            (Some(track), Some(event)) => format!("{tracks} track(s), {events} event(s) skipped · {track:?} / {event:?}"),
            (Some(track), None) => format!("{tracks} track(s) skipped · {track:?}"),
            (None, Some(event)) => format!("{events} event(s) skipped · {event:?}"),
            (None, None) => return None,
        };
        Some(Self { summary, confirmed: false, token: Self::next_token() })
    }

    fn next_token() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    pub fn action(&self) -> String {
        let name = if self.confirmed { "Btn_Tl2dCancelCleanup" } else { "Btn_Tl2dDismissLoadDiag" };
        format!("{name}@{}", self.token)
    }

    fn set_confirmed(&mut self, confirmed: bool) {
        self.confirmed = confirmed;
        self.token = Self::next_token();
    }
}

impl Timeline2D {
    pub(super) fn has_event_drafts(&self, guid: AssetGuid) -> bool {
        self.event_drafts.iter().any(|draft| draft.guid == guid)
    }

    pub(super) fn clip_dirty(&self, guid: AssetGuid) -> bool {
        self.has_event_drafts(guid)
            || self.disk.get(&guid).and_then(|disk| disk.notice.as_ref()).is_some_and(|notice| notice.confirmed)
            || self.documents.get(&guid).is_some_and(History::dirty)
    }

    fn invalidate_cleanup(&mut self, guid: AssetGuid) {
        if let Some(notice) = self.disk.get_mut(&guid).and_then(|disk| disk.notice.as_mut()) {
            notice.set_confirmed(false);
        }
    }
}

pub(crate) fn dirty_clips(state: &EditorState) -> Vec<AssetGuid> {
    let mut guids: Vec<_> = state.anim2d.documents.keys().copied().filter(|&guid| state.anim2d.clip_dirty(guid)).collect();
    guids.sort_unstable();
    guids
}

pub(crate) fn load_notice(state: &EditorState) -> Option<&LoadNotice> {
    state.anim2d.disk.get(&state.anim2d.active.as_ref()?.guid)?.notice.as_ref()
}

pub(crate) fn load_clip(state: &mut EditorState, reference: &ClipRef) -> Result<(), String> {
    let guid = reference.guid;
    let source = motion_path(state, guid, &reference.path, ImporterKind::Animation2DClip)
        .and_then(|path| fs::read_to_string(&path).map(|text| (path, text)).map_err(|e| e.to_string()));
    let active = state.anim2d.active.as_ref().is_some_and(|reference| reference.guid == guid);
    let (path, source) = source.inspect_err(|_| {
        if active { events::finish_input(state); }
        state.anim2d.invalidate_cleanup(guid);
    })?;
    let hash = blake3::hash(source.as_bytes());
    let previous = state.anim2d.disk.get(&guid);
    if previous.is_some_and(|disk| disk.hash == hash && disk.path == path) && state.anim2d.documents.contains_key(&guid) {
        return Ok(());
    }
    let same_contents = previous.is_some_and(|disk| disk.hash == hash);
    // Commit against the old event list before accepting a replacement from the asset worker.
    if active { events::finish_input(state); }
    state.anim2d.invalidate_cleanup(guid);
    let (clip, diagnostics) = AnimationClip2D::from_ron(&source).map_err(|e| e.to_string())?;
    for diagnostic in &diagnostics { state.log("WARN", format!("Animation 2D: {diagnostic}")); }

    // A refresh of an edited document must never substitute warnings from another
    // disk version, even when both versions decode to exactly the same valid clip.
    let current = state.anim2d.documents.get(&guid);
    if !same_contents && (current.is_some_and(History::dirty) || state.anim2d.has_event_drafts(guid)) {
        return Ok(());
    }
    let saved = clip.to_ron().map_err(|e| e.to_string())?;
    if current.is_none_or(|doc| doc.saved != saved) {
        state.anim2d.documents.insert(guid, History::new(clip, saved));
    }
    state.anim2d.disk.insert(guid, Baseline { path, hash, notice: LoadNotice::new(&diagnostics) });
    Ok(())
}

fn check_source(state: &EditorState, guid: AssetGuid, path: &Path, hash: blake3::Hash) -> io::Result<()> {
    let meta = AssetMeta::read(path, &state.rel_path(path), ImporterKind::Animation2DClip).map_err(io::Error::other)?;
    if meta.guid != guid || meta.importer != ImporterKind::Animation2DClip
        || blake3::Hasher::new().update_reader(fs::File::open(path)?)?.finalize() != hash
    {
        return Err(io::Error::other(CONFLICT));
    }
    Ok(())
}

fn checked_target(state: &mut EditorState, guid: AssetGuid) -> Result<PathBuf, String> {
    let target = motion_path(state, guid, "", ImporterKind::Animation2DClip).and_then(|path| {
        let disk = state.anim2d.disk.get(&guid).ok_or("Animation Clip has no disk baseline")?;
        if disk.notice.is_some() && disk.path != path { return Err(CONFLICT.into()); }
        check_source(state, guid, &path, disk.hash).map_err(|e| e.to_string())?;
        Ok(path)
    });
    target.inspect_err(|_| state.anim2d.invalidate_cleanup(guid))
}

pub(super) fn cleanup_command(state: &mut EditorState, name: &str) {
    let Some(active) = &state.anim2d.active else { return };
    let guid = active.guid;
    let Some(notice) = load_notice(state) else { return };
    if state.anim2d.read_only || state.is_playing || state.anim2d.motion_missing || notice.action() != name { return; }
    let confirm = !notice.confirmed;
    if confirm && let Err(error) = checked_target(state, guid) {
        state.log("ERR", error);
        return;
    }
    if let Some(notice) = state.anim2d.disk.get_mut(&guid).and_then(|disk| disk.notice.as_mut()) {
        notice.set_confirmed(confirm);
    }
}

pub(super) fn save_clip(state: &mut EditorState) -> Result<(), String> {
    if state.anim2d.read_only { return Ok(()); }
    let Some(guid) = state.anim2d.active.as_ref().map(|reference| reference.guid) else { return Ok(()) };
    save_clip_document(state, guid)
}

/// Also used by the leave prompt, which may target an inactive document.
pub(crate) fn save_clip_document(state: &mut EditorState, guid: AssetGuid) -> Result<(), String> {
    if state.is_playing { return Err("Return to Edit Mode to save an Animation Clip".into()); }
    if state.anim2d.active.as_ref().is_some_and(|active| active.guid == guid) {
        events::finish_input(state);
        if let Some(error) = events::save_error(state) { return Err(error); }
    }
    if state.anim2d.has_event_drafts(guid) { return Err("Use Review event in Timeline to fix or cancel the pending fields before saving".into()); }
    let path = checked_target(state, guid)?;
    let doc = state.anim2d.documents.get(&guid).ok_or("Animation Clip is not open")?;
    let disk = &state.anim2d.disk[&guid];
    let body = doc.value.to_ron().map_err(|e| e.to_string())?;
    if !disk.notice.as_ref().is_some_and(|notice| notice.confirmed) {
        if body == doc.saved { return Ok(()); }
        if let Some(notice) = &disk.notice {
            return Err(format!("{} · Confirm removal in Timeline before saving this clip", notice.summary));
        }
    }
    crate::scene_document::atomic_write_checked(&path, body.as_bytes(), true, || check_source(state, guid, &path, disk.hash))
        .map_err(|e| e.to_string()).inspect_err(|_| state.anim2d.invalidate_cleanup(guid))?;
    crate::inspector_anim2d::events::invalidate_clip_cache(&path);
    state.anim2d.disk.insert(guid, Baseline { path, hash: blake3::hash(body.as_bytes()), notice: None });
    state.anim2d.documents.get_mut(&guid).unwrap().saved = body;
    Ok(())
}
