use crate::{launch_runner::Failure, path_fmt::{clean_error_text, middle_elide_path, wrap_text}, shell::*};
use me_project::ProjectError;
use me_ui::{UiNodeId, UiStyle};
use std::path::Path;

// Ui::label_box insets both sides by four logical pixels.
const LABEL_INSET: f32 = 8.0;
const CARD_PAD: f32 = 4.0;
const GAP: f32 = 2.0;
const CODE_H: f32 = 18.0;
const PATH_H: f32 = 16.0;
const ACTION_H: f32 = 24.0;
const ROW_GAP: f32 = 6.0;

pub struct WrappedLabel {
    lines: Vec<String>,
    size: f32,
}

impl WrappedLabel {
    /// Slot width includes the label's own horizontal padding.
    pub fn new(text: &str, width: f32, size: f32, max_lines: usize) -> Self {
        Self { lines: wrap_text(text, width - LABEL_INSET, size, max_lines), size }
    }

    pub fn for_error(error: &ProjectError, path_override: Option<&Path>, width: f32, size: f32) -> Self {
        Self::for_error_with_limit(error, path_override, width, size, 3)
    }

    pub fn for_error_with_limit(error: &ProjectError, path_override: Option<&Path>, width: f32, size: f32, max_lines: usize) -> Self {
        let clean = clean_error_text(&error.message);
        let (path, reason) = split_error(&clean);
        let path = path_override.or(path);
        let mut label = Self::new(&format!("{}: {reason}", error.code), width, size, max_lines - usize::from(path.is_some()));
        if let Some(path) = path {
            label.lines.push(middle_elide_path(path, width - LABEL_INSET, size));
        }
        label
    }

    fn line_height(&self) -> f32 { (self.size * 1.35 + 1.0).ceil() }

    pub fn height(&self) -> f32 { self.lines.len() as f32 * self.line_height() }
}

impl Ui<'_> {
    pub fn wrapped_label(&mut self, parent: UiNodeId, id: &str, label: &WrappedLabel, color: Color) {
        self.wrapped_label_sized(parent, id, label, color, label.line_height());
    }

    pub fn wrapped_label_sized(&mut self, parent: UiNodeId, id: &str, label: &WrappedLabel, color: Color, height: f32) {
        for (i, line) in label.lines.iter().enumerate() {
            let name = if i == 0 { id.to_owned() } else { format!("{id}::line_{i}") };
            self.label(parent, &name, line, color, label.size, height);
        }
    }
}

// ProjectError::at puts the association before the cause. A drive colon and a
// RON line:column pair both lack the delimiter's trailing space.
fn split_error(text: &str) -> (Option<&Path>, &str) {
    let annotated = if let Some(rest) = text.strip_prefix("Open ") { rest.split_once(" failed: ") }
        else { text.strip_prefix("load scene ").unwrap_or(text).split_once(": ") };
    if let Some((path, reason)) = annotated
        && (Path::new(path).is_absolute() || path.starts_with(r"\\") || path.as_bytes().get(1..3).is_some_and(|bytes| matches!(bytes, b":\\" | b":/")))
    {
        return (Some(Path::new(path)), reason);
    }
    (None, text)
}

pub struct LaunchDiagnosticsCard {
    code: String,
    path: Option<String>,
    message: WrappedLabel,
    timeout: bool,
    retry_ready: bool,
    actions: Vec<RecoveryAction>,
    rows: usize,
}

struct RecoveryAction { id: &'static str, label: &'static str, width: f32, row: usize }

impl LaunchDiagnosticsCard {
    /// Width is the logical slot width inside the scroll area. A retry hint
    /// passed by the retry state indicates that recovery is ready.
    pub fn new(failure: &Failure, retry_hint: Option<&str>, width: f32) -> Self {
        let inner = width - 2.0 * CARD_PAD;
        let error = &failure.error;
        let clean = clean_error_text(&error.message);
        let (path, cause) = split_error(&clean);
        let (repeated, nested_cause) = split_error(cause);
        let cause = if repeated.is_some() && repeated == path { nested_cause } else { cause };
        let timeout = error.code == "StartupTimeout";
        let retry_hint = retry_hint.filter(|_| !timeout);
        let message = if let Some(hint) = retry_hint { format!("{}\n{cause}", clean_error_text(hint)) } else { cause.to_owned() };
        let code = if retry_hint.is_some() && matches!(error.code.as_str(), "EngineUnavailable" | "VersionMismatch" | "EngineIdentityMismatch") {
            "EngineUpdated · Ready to Retry".into()
        } else { error.code.clone() };
        let mut card = Self { code, path: path.map(|path| middle_elide_path(path, inner - LABEL_INSET, 10.0)),
            message: WrappedLabel::new(&message, inner, 10.0, 3), timeout, retry_ready: retry_hint.is_some(), actions: vec![], rows: 0 };
        let mut used = 0.0;
        let mut button = |id, label, preferred: f32| {
            let width = preferred.min(inner.max(0.0));
            if used == 0.0 || used + ROW_GAP + width > inner {
                card.rows += 1;
                used = width;
            } else { used += ROW_GAP + width; }
            card.actions.push(RecoveryAction { id, label, width, row: card.rows - 1 });
        };
        if timeout {
            button("HubKeepWaiting", "Keep Waiting", 90.0);
            button("HubCancelLaunch", "Cancel & Unlock", 112.0);
        } else {
            button("HubRetryLaunch", "Retry Launch", 89.0);
            if failure.attempt_dir.is_some() { button("HubOpenLogs", "Open Logs", 76.0); }
            if error.code == "UnsupportedSceneForTarget" {
                button("HubOpenInEditorInstead", "Open in Editor", 100.0);
                button("HubPickCompatibleScene", "Choose Compatible Scene…", 194.0);
            }
        }
        card
    }

    pub fn height(&self) -> f32 {
        2.0 * CARD_PAD + CODE_H + if self.path.is_some() { PATH_H + GAP } else { 0.0 }
            + self.message.height() + if self.message.lines.is_empty() { 0.0 } else { GAP }
            + self.rows as f32 * (ACTION_H + GAP)
    }

    pub fn build(&self, ui: &mut Ui<'_>, parent: UiNodeId) {
        let card = ui.panel(parent, "LaunchDiagnosticsCard", UiStyle { height: Some(self.height()), padding: CARD_PAD, gap: GAP, fill_color: CARD, flex_shrink: 0.0, ..Default::default() });
        let tone = if self.retry_ready { CYAN } else if self.timeout { AMBER } else { RED };
        ui.label(card, "LaunchDiagnosticsCard::code", &self.code, tone, 12.0, CODE_H);
        if let Some(path) = &self.path { ui.label(card, "LaunchDiagnosticsCard::path", path, TEXT, 10.0, PATH_H); }
        if !self.message.lines.is_empty() {
            let message = ui.panel(card, "LaunchDiagnosticsCard::message::group", UiStyle { height: Some(self.message.height()), gap: 0.0, flex_shrink: 0.0, ..Default::default() });
            ui.wrapped_label(message, "LaunchDiagnosticsCard::message", &self.message, TEXT);
        }
        for i in 0..self.rows {
            let name = if i == 0 { "LaunchDiagnosticsCard::actions".into() } else { format!("LaunchDiagnosticsCard::actions::line_{i}") };
            let actions = ui.row(card, &name, Some(ACTION_H), CLEAR);
            for item in self.actions.iter().filter(|item| item.row == i) {
                ui.button(actions, item.id, item.label, (Some(item.width), ACTION_H), if self.retry_ready && item.id == "HubRetryLaunch" { PINK } else { CARD }, true);
            }
        }
    }
}

pub struct StateCorruptBanner {
    message: WrappedLabel,
    can_reset: bool,
}

impl StateCorruptBanner {
    /// Width is the logical main page width after removing the navigation rail.
    pub fn new(error: &ProjectError, width: f32) -> Self {
        Self { message: WrappedLabel::for_error(error, None, width - 12.0, 12.0), can_reset: error.code == "StateCorrupt" }
    }

    pub fn height(&self) -> f32 { 12.0 + self.message.height() + if self.can_reset { 26.0 + GAP } else { 0.0 } }

    pub fn build(&self, ui: &mut Ui<'_>, parent: UiNodeId) {
        let banner = ui.panel(parent, "HubStateCorruptBanner", UiStyle { height: Some(self.height()), padding: 6.0, gap: GAP, fill_color: CARD, flex_shrink: 0.0, ..Default::default() });
        let message = ui.panel(banner, "HubStateCorruptBanner::group", UiStyle { height: Some(self.message.height()), gap: 0.0, flex_shrink: 0.0, ..Default::default() });
        ui.wrapped_label(message, "HubStateCorruptBanner::message", &self.message, RED);
        if self.can_reset { ui.button(banner, "HubBackupResetStateBtn", "Backup Original & Reset Clean State", (None, 26.0), CARD, true); }
    }
}

#[cfg(test)]
mod path_fmt_view {
    use super::*;
    use crate::path_fmt::text_width;

    const ROOT: &str = r"\\?\G:\工程 工作区\超长层级一 超长层级一\超长层级二 超长层级二\已迁移 星海 2D 工程";

    #[test]
    fn scene_path_is_separate_from_editor_and_player_causes() {
        let path = format!(r"{ROOT}\assets\scenes\中文 场景.mscene.ron");
        let cause = "1:1: expected scene magic or RON header";
        for message in [format!("{path}: Open {path} failed: {cause}"), format!("load scene {path}: {cause}")] {
            let failure = Failure::from(ProjectError::new("SceneLoadFailed", message));
            let card = LaunchDiagnosticsCard::new(&failure, None, 248.0);
            let shown = card.path.as_deref().unwrap();
            assert!(shown.ends_with("中文 场景.mscene.ron") && !shown.contains(r"\\?\"));
            assert_eq!(card.message.lines.join(" "), cause);
            assert_eq!(card.height(), 87.0);
        }
    }

    #[test]
    fn banner_and_modal_keep_the_cause_and_conflict_name() {
        let corrupt = ProjectError::at("StateCorrupt", Path::new(&format!(r"{ROOT}\hub_projects.ron")), "19:27: expected a record");
        let banner = StateCorruptBanner::new(&corrupt, 360.0);
        assert!(banner.can_reset);
        assert!(banner.message.lines.join(" ").contains("19:27: expected a record"));
        assert!(banner.message.lines.last().unwrap().ends_with("hub_projects.ron"));
        assert_eq!(banner.height(), banner.message.height() + 40.0);
        for (error, detected, cause) in [
            (ProjectError::at("DestinationExists", Path::new(ROOT), "folder already exists"), None, "folder already exists"),
            (ProjectError::at("SelectProjectRoot", Path::new(&format!(r"{ROOT}\场景.mscene.ron")), "select the folder containing meproject.ron"),
                Some(Path::new(ROOT)), "select the folder containing meproject.ron"),
        ] {
            let label = WrappedLabel::for_error(&error, detected, 330.0, 11.0);
            assert!((2..=3).contains(&label.lines.len()));
            assert!(label.lines.join(" ").contains(cause));
            assert!(label.lines.last().unwrap().ends_with("已迁移 星海 2D 工程"));
            assert!(label.lines.iter().all(|line| text_width(line, 11.0) <= 330.0 - LABEL_INSET && !line.contains(r"\\?\")));
        }
    }

    #[test]
    fn recovery_actions_contribute_their_rows_to_height() {
        let failure = Failure { error: ProjectError::new("UnsupportedSceneForTarget", "Choose a compatible scene."), attempt_dir: Some("logs".into()), lock_conflict: None };
        let wide = LaunchDiagnosticsCard::new(&failure, None, 520.0);
        let narrow = LaunchDiagnosticsCard::new(&failure, None, 248.0);
        assert_eq!(wide.rows, 1);
        assert_eq!(narrow.rows, 3);
        assert_eq!(narrow.height(), wide.height() + 2.0 * (ACTION_H + GAP));
        let engine = Failure::from(ProjectError::new("VersionMismatch", "Engine could not be found"));
        let ready = LaunchDiagnosticsCard::new(&engine, Some("Matching engine verified · Click Retry Launch"), 248.0);
        assert_eq!(ready.code, "EngineUpdated · Ready to Retry");
        assert!(ready.retry_ready && ready.path.is_none());
    }
}
