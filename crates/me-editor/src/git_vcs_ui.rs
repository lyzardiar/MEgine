//! Dockable Git Version Control panel (`git_vcs`).

use crate::git_vcs::GitEntry;
use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const PANEL_ID: &str = "git_vcs";
pub(crate) const PANEL_TITLE: &str = "Version Control (Git)";
pub(crate) const COMMIT_INPUT_ID: &str = "GitCommitMessageInput";

fn status_badge(tree: &mut UiTree, id: String, label: &str, color: [f32; 4]) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Label { text: label.to_owned(), font_size: 10.5 },
        UiStyle {
            width: Some(18.0),
            height: Some(16.0),
            text_color: color,
            font: FontKind::Mono,
            flex_shrink: 0.0,
            ..Default::default()
        },
    )
}

fn entry_row(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    section: &str,
    entry: &GitEntry,
    staged: bool,
) {
    let status = if staged {
        entry.index_status.unwrap_or_else(|| entry.primary_status())
    } else {
        entry.worktree_status.unwrap_or_else(|| entry.primary_status())
    };
    let row = kit::row(tree, format!("GitRow_{section}_{}", entry.path), 22.0, 6.0, [8.0, 8.0]);
    let bdg = status_badge(
        tree,
        format!("GitRowBadge_{section}_{}", entry.path),
        status.badge_label(),
        status.badge_color(),
    );
    let path_lbl = kit::text_grow(
        tree,
        format!("GitRowPath_{section}_{}", entry.path),
        &entry.path,
        11.0,
        pk::TEXT,
        FontKind::Mono,
    );
    let diff_id = if staged {
        format!("GitVcsDiffStaged::{}", entry.path)
    } else {
        format!("GitVcsDiffUnstaged::{}", entry.path)
    };
    let diff_btn = kit::text_btn(
        tree,
        state,
        &diff_id,
        None,
        "Diff",
        false,
        18.0,
        true,
        false,
        pk::MUTED,
    );
    let (action_id, action_lbl, action_col) = if staged {
        (format!("GitVcsUnstage::{}", entry.path), "Unstage", pk::WARN)
    } else {
        (format!("GitVcsStage::{}", entry.path), "Stage", pk::OK)
    };
    let act_btn = kit::text_btn(tree, state, &action_id, None, action_lbl, false, 18.0, true, false, action_col);
    tree.add_child(row, bdg);
    tree.add_child(row, path_lbl);
    tree.add_child(row, diff_btn);
    tree.add_child(row, act_btn);
    tree.add_child(parent, row);
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn(
        "GitVcsPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 4.0,
            pad: Some([8.0, 8.0, 8.0, 8.0]),
            fill_color: pk::EDITOR,
            corner_radius: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let vcs = &state.git_vcs;
    let snap = &vcs.snapshot;

    // Header toolbar: branch + ahead/behind + Refresh + Stage All
    let hdr = kit::row(tree, "GitVcsHeader", 26.0, 6.0, [4.0, 4.0]);
    let ic_node = kit::icon(tree, "GitVcsHeaderIc", ic::GIT_BRANCH, 13.0, pk::ACCENT);
    let branch_text = if snap.is_repo {
        let mut s = if snap.branch.is_empty() { "HEAD".to_owned() } else { snap.branch.clone() };
        if snap.ahead > 0 || snap.behind > 0 {
            s.push_str(&format!("  ↑{} ↓{}", snap.ahead, snap.behind));
        }
        s
    } else if snap.error.is_some() {
        "Git unavailable".to_owned()
    } else {
        "Not a Git repository".to_owned()
    };
    let branch_lbl = kit::text_grow(tree, "GitVcsBranch", &branch_text, 12.0, pk::HI, FontKind::SansSemibold);
    let refresh_btn = kit::text_btn(tree, state, "GitVcsRefresh", Some(ic::REFRESH_CW), "Refresh", false, 22.0, true, false, pk::HI);
    tree.add_child(hdr, ic_node);
    tree.add_child(hdr, branch_lbl);
    tree.add_child(hdr, refresh_btn);
    if snap.is_repo {
        let stage_all = kit::text_btn(tree, state, "GitVcsStageAll", Some(ic::PLUS), "Stage All", false, 22.0, true, false, pk::OK);
        tree.add_child(hdr, stage_all);
    }
    tree.add_child(root, hdr);
    let sep0 = kit::hline(tree, "GitVcsSep0");
    tree.add_child(root, sep0);

    if let Some(err) = &snap.error {
        let msg = kit::text(tree, "GitVcsError", err, 11.5, pk::ERR, FontKind::Sans, None);
        tree.add_child(root, msg);
        return root;
    }
    if !snap.is_repo {
        let msg = kit::text(
            tree,
            "GitVcsNoRepo",
            "Initialize a Git repository in the project root to view status and commit changes.",
            11.5,
            pk::MUTED,
            FontKind::Sans,
            None,
        );
        tree.add_child(root, msg);
        return root;
    }

    let staged: Vec<&GitEntry> = snap.entries.iter().filter(|e| e.is_staged()).collect();
    let unstaged: Vec<&GitEntry> = snap.entries.iter().filter(|e| e.is_unstaged()).collect();

    // Scrollable region for Staged + Unstaged + Diff so the Commit bar stays pinned.
    let top_h = 26.0 + 1.0 + 16.0 + 8.0;
    let bot_h = 26.0 + 1.0 + 16.0 + if vcs.status_message.is_empty() { 0.0 } else { 20.0 };
    let scroll_h = (h - top_h - bot_h).max(40.0);
    let diff_lines = if vcs.diff_preview.is_empty() { 0 } else { vcs.diff_preview.lines().take(12).count() };
    let content_h = 20.0 + staged.len() as f32 * 26.0 + 5.0 + 20.0 + unstaged.len() as f32 * 26.0
        + if diff_lines > 0 { 38.0 + diff_lines as f32 * 15.0 } else { 0.0 };
    let max_scroll = (content_h - scroll_h).max(0.0);
    let scroll_y = vcs.scroll.get().clamp(0.0, max_scroll);
    vcs.scroll.set(scroll_y);
    vcs.scroll_max.set(max_scroll);

    let scroll_w = (w - 16.0).max(80.0);
    let bar_w = if max_scroll > 0.0 { 10.0 } else { 0.0 };
    let scroll_box = tree.spawn(
        "GitVcsScroll",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(scroll_w),
            height: Some(scroll_h),
            flex_grow: 1.0,
            flex_shrink: 1.0,
            gap: 0.0,
            corner_radius: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let list_col = tree.spawn(
        "GitVcsScrollContent",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some((scroll_w - bar_w).max(60.0)),
            gap: 4.0,
            corner_radius: 0.0,
            absolute_pos: Some([0.0, -scroll_y]),
            ..Default::default()
        },
    );

    // Staged section
    let staged_hdr = kit::text(
        tree,
        "GitVcsStagedHdr",
        &format!("STAGED CHANGES ({})", staged.len()),
        10.5,
        pk::OK,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(list_col, staged_hdr);
    for entry in &staged {
        entry_row(tree, state, list_col, "staged", entry, true);
    }

    let sep1 = kit::hline(tree, "GitVcsSep1");
    tree.add_child(list_col, sep1);

    // Unstaged section
    let unstaged_hdr = kit::text(
        tree,
        "GitVcsUnstagedHdr",
        &format!("CHANGES ({})", unstaged.len()),
        10.5,
        pk::WARN,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(list_col, unstaged_hdr);
    for entry in &unstaged {
        entry_row(tree, state, list_col, "unstaged", entry, false);
    }

    if !vcs.diff_preview.is_empty() {
        let sep2 = kit::hline(tree, "GitVcsSep2");
        tree.add_child(list_col, sep2);
        let diff_title = vcs.selected_diff_path.as_deref().unwrap_or("Diff");
        let diff_hdr = kit::text(tree, "GitVcsDiffHdr", &format!("DIFF · {diff_title}"), 10.5, pk::ACCENT, FontKind::SansSemibold, None);
        tree.add_child(list_col, diff_hdr);
        let snippet: String = vcs.diff_preview.lines().take(12).collect::<Vec<_>>().join("\n");
        let diff_box = tree.spawn(
            "GitVcsDiffBox",
            WidgetKind::Label { text: snippet, font_size: 10.5 },
            UiStyle {
                fill_color: pk::CANVAS,
                pad: Some([6.0, 6.0, 6.0, 6.0]),
                corner_radius: 3.0,
                border_width: 1.0,
                border_color: pk::LINE,
                text_color: pk::TEXT,
                font: FontKind::Mono,
                ..Default::default()
            },
        );
        tree.add_child(list_col, diff_box);
    }
    tree.add_child(scroll_box, list_col);
    if max_scroll > 0.0 {
        let thumb_h = (scroll_h * (scroll_h / content_h.max(1.0))).clamp(20.0, scroll_h);
        let thumb_y = (scroll_h - thumb_h) * (scroll_y / max_scroll);
        let track = tree.spawn(
            "GitVcsScrollbar",
            WidgetKind::Panel,
            UiStyle {
                width: Some(bar_w),
                height: Some(scroll_h),
                absolute_pos: Some([scroll_w - bar_w, 0.0]),
                fill_color: pk::LINE,
                corner_radius: 0.0,
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        let thumb = tree.spawn(
            "GitVcsScrollThumb",
            WidgetKind::Panel,
            UiStyle {
                width: Some(bar_w - 4.0),
                height: Some(thumb_h),
                absolute_pos: Some([2.0, thumb_y]),
                fill_color: pk::MUTED,
                corner_radius: 3.0,
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        tree.add_child(track, thumb);
        tree.add_child(scroll_box, track);
    }
    tree.add_child(root, scroll_box);

    let sep3 = kit::hline(tree, "GitVcsSep3");
    tree.add_child(root, sep3);

    // Pinned Commit bar
    let commit_row = kit::row(tree, "GitVcsCommitRow", 26.0, 6.0, [2.0, 2.0]);
    tree.get_mut(commit_row).unwrap().style.flex_shrink = 0.0;
    let focused = state.focused_input == FocusedInput::GitCommitMessage;
    let input = kit::search_box(
        tree,
        COMMIT_INPUT_ID,
        &vcs.commit_message,
        "Commit message…",
        focused,
        &state.ime_preedit,
    );
    let commit_btn = kit::text_btn(tree, state, "GitVcsCommit", Some(ic::CHECK), "Commit", false, 22.0, true, true, pk::HI);
    tree.add_child(commit_row, input);
    tree.add_child(commit_row, commit_btn);
    tree.add_child(root, commit_row);

    if !vcs.status_message.is_empty() {
        let status_lbl = kit::text(tree, "GitVcsStatusMsg", &vcs.status_message, 10.5, pk::MUTED, FontKind::Sans, None);
        tree.get_mut(status_lbl).unwrap().style.flex_shrink = 0.0;
        tree.add_child(root, status_lbl);
    }

    root
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    match name {
        "Win_GitVcs" => {
            state.open_dock_panel(PANEL_ID, PANEL_TITLE, &["project", "console", "profiler"]);
            state.focus_panel = FocusPanel::GitVcs;
            let root = state.project_root.clone();
            state.git_vcs.request_refresh(root);
            true
        }
        "GitVcsRefresh" => {
            let root = state.project_root.clone();
            state.git_vcs.request_refresh(root);
            true
        }
        "GitVcsStageAll" => {
            let root = state.project_root.clone();
            if let Err(err) = state.git_vcs.stage_all(&root) {
                state.git_vcs.status_message = err;
            }
            true
        }
        "GitVcsCommit" => {
            let root = state.project_root.clone();
            let msg = state.git_vcs.commit_message.clone();
            match state.git_vcs.commit(&root, &msg) {
                Ok(ok) => state.log("INFO", format!("[Git] {ok}")),
                Err(err) => {
                    state.git_vcs.status_message = err.clone();
                    state.log("WARN", format!("[Git] {err}"));
                }
            }
            true
        }
        COMMIT_INPUT_ID => {
            state.focused_input = FocusedInput::GitCommitMessage;
            state.focus_panel = FocusPanel::GitVcs;
            true
        }
        other => {
            let root = state.project_root.clone();
            if let Some(rel) = other.strip_prefix("GitVcsStage::") {
                if let Err(err) = state.git_vcs.stage_file(&root, rel) {
                    state.git_vcs.status_message = err;
                }
                return true;
            }
            if let Some(rel) = other.strip_prefix("GitVcsUnstage::") {
                if let Err(err) = state.git_vcs.unstage_file(&root, rel) {
                    state.git_vcs.status_message = err;
                }
                return true;
            }
            if let Some(rel) = other.strip_prefix("GitVcsDiffStaged::") {
                if let Err(err) = state.git_vcs.diff_summary(&root, rel, true) {
                    state.git_vcs.status_message = err;
                }
                return true;
            }
            if let Some(rel) = other.strip_prefix("GitVcsDiffUnstaged::") {
                if let Err(err) = state.git_vcs.diff_summary(&root, rel, false) {
                    state.git_vcs.status_message = err;
                }
                return true;
            }
            false
        }
    }
}
