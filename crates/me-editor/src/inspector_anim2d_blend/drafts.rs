//! Staged trees are attached to a controller and its uniquely named base state.
//! The visible sidebar is disposable. A selection change only parks its draft.
use super::*;
use std::{collections::BTreeMap, sync::atomic::{AtomicU64, Ordering}};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Target {
    guid: AssetGuid,
    name: String,
}

pub(super) struct Parked {
    token: u64,
    linear: Option<BlendTree1D>,
    directional: directional::Editor,
    adding: bool,
    threshold_entered: bool,
    error: Option<(String, String)>,
    rejected_threshold: Option<String>,
}

impl Target {
    pub(super) fn selected(state: &EditorState) -> Option<Self> {
        let guid = state.animator2d.active.as_ref()?.guid;
        let ctrl = &state.animator2d.docs.get(&guid)?.value;
        let node = ctrl.states.get(super::selected(state)?)?;
        if ctrl.states.iter().filter(|other| other.name == node.name).count() != 1 { return None; }
        Some(Self { guid, name: node.name.clone() })
    }
}

impl Sidebar {
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some() || self.directional.draft.is_some()
    }

    fn targets(&self) -> impl Iterator<Item = &Target> {
        self.parked.keys().chain(self.target.iter().filter(|_| self.editing()))
    }

    pub(crate) fn pending_for(&self, guid: AssetGuid) -> Option<&str> {
        self.targets().find(|target| target.guid == guid).map(|target| target.name.as_str())
    }

    pub(crate) fn pending_summary(&self) -> Option<(usize, AssetGuid, &str)> {
        let first = self.targets().next()?;
        Some((self.targets().count(), first.guid, &first.name))
    }

    pub(crate) fn protects(&self, guid: AssetGuid, name: &str) -> bool {
        self.targets().any(|t| t.guid == guid && t.name == name)
    }

    pub(crate) fn missing_target(&self, guid: AssetGuid, ctrl: &AnimatorController) -> bool {
        self.targets().any(|target| target.guid == guid
            && ctrl.states.iter().filter(|node| node.name == target.name).count() != 1)
    }

    pub(crate) fn history_conflict(&self, guid: AssetGuid, before: &AnimatorController, after: &AnimatorController) -> bool {
        self.missing_target(guid, after) || self.targets().filter(|target| target.guid == guid).any(|target| {
            let old = before.states.iter().find(|node| node.name == target.name);
            let new = after.states.iter().find(|node| node.name == target.name);
            !matches!((old, new), (Some(a), Some(b)) if a.motion_2d == b.motion_2d
                && a.blend_tree_1d == b.blend_tree_1d && a.blend_tree_2d_directional == b.blend_tree_2d_directional
                && a.blend_tree_2d_cartesian == b.blend_tree_2d_cartesian)
        })
    }

    pub(super) fn park(&mut self) -> BTreeMap<Target, Parked> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if self.editing() && let Some(target) = self.target.take() {
            self.parked.insert(target, Parked {
                token: NEXT.fetch_add(1, Ordering::Relaxed),
                linear: self.draft.take(),
                directional: std::mem::take(&mut self.directional),
                adding: self.adding,
                threshold_entered: self.threshold_entered,
                error: self.error.take(),
                rejected_threshold: self.rejected_threshold.take(),
            });
        }
        std::mem::take(&mut self.parked)
    }
}

pub(super) fn bound(state: &EditorState) -> bool {
    let side = &state.animator2d.blend;
    !side.editing() || side.target.is_some() && side.target == Target::selected(state)
}

pub(super) fn pending(state: &EditorState) -> Option<u64> {
    state.animator2d.blend.parked.get(&Target::selected(state)?).map(|draft| draft.token)
}

pub(super) fn intercept(state: &mut EditorState, id: &str) -> bool {
    let resume = id.strip_prefix("AnimBtResume@");
    let discard = id.strip_prefix("AnimBtDiscard@");
    if let Some(token) = resume.or(discard) {
        let Some(target) = Target::selected(state) else { return true };
        let side = &mut state.animator2d.blend;
        if side.editing() || side.parked.get(&target).is_none_or(|draft| Some(draft.token) != token.parse().ok()) {
            return true;
        }
        let Some(draft) = side.parked.remove(&target) else { return true };
        if resume.is_some() {
            side.target = Some(target);
            side.draft = draft.linear;
            side.directional = draft.directional;
            side.adding = draft.adding;
            side.threshold_entered = draft.threshold_entered;
            side.error = draft.error;
            side.rejected_threshold = draft.rejected_threshold;
        }
        set_focus(state, "AnimBtMotion");
        return true;
    }
    if !bound(state) || state.animator2d.missing { return true; }
    // Parameter commands belong to the controller rather than the selected motion.
    if id.starts_with("AnimBtType_") || id.starts_with("AnimBtSetType_") || id.starts_with("Input_AnimBtName_")
        || id.starts_with("Input_AnimBtDefault_") || id.starts_with("AnimBtDelete_") { return false; }
    if pending(state).is_some() { return true; }
    if matches!(id, "AnimBtEnable" | "AnimBtDirEnable" | "AnimBtCartEnable" | "AnimBtDisable") && state.animator2d.blend.editing() {
        state.log("WARN", "Apply or cancel this Blend Tree before changing motion type.");
        return true;
    }
    if matches!(id, "AnimBtEnable" | "AnimBtDirEnable" | "AnimBtCartEnable" | "AnimBtAdd" | "AnimBtDirAdd") {
        let Some(target) = Target::selected(state) else {
            state.log("WARN", "Select a uniquely named base state to edit its Blend Tree.");
            return true;
        };
        state.animator2d.blend.target = Some(target);
    }
    false
}
