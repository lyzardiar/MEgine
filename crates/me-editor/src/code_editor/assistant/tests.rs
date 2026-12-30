use super::*;
use std::{fs, path::Path};

mod copilot_offline;
mod context;

pub(super) fn editor(source: &str) -> (me_project::StagingDir, EditorState, PathBuf) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/editor-code/assistant-tests");
    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_replay(stage.path());
    let path = assets.join("script.js");
    fs::write(&path, source).unwrap();
    crate::code_editor::open(&mut state, &path);
    (stage, state, path)
}

fn select(state: &mut EditorState, source: &str) {
    let buffer = &mut state.code.current().unwrap().buffer;
    let start = buffer.text.find(source).unwrap();
    buffer.set(start, false);
    buffer.set(start + source.len(), true);
}

fn propose(state: &mut EditorState, text: &str) -> String {
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    finish(state, "Proposed change.".into(), vec![(0, text.into())], None);
    state.agent.ui.code.changes[0].id.clone()
}

fn turn(state: &mut EditorState, role: TurnRole, text: &str) {
    state.agent.orchestrator.sessions.active_mut().push_turn(role, text, Vec::new(), None);
}

#[test]
fn shares_only_the_explicit_unsaved_selection_and_project_relative_label() {
    let (_stage, mut state, path) = editor("// before-private\r\nconst name = 'old';\r\n// after-private\r\n");
    let hidden = state.assets_root.join("other.js");
    fs::write(&hidden, "unattached script").unwrap();
    state.agent.orchestrator.sessions.active_mut().attach(me_agent::ContextAttachment::File { path: hidden.display().to_string() });
    select(&mut state, "old");
    state.code.current().unwrap().buffer.insert("世界");
    let selected = "const name = '世界';";
    select(&mut state, selected);
    attach(&mut state);

    let attached = state.agent.ui.code.context.first().unwrap();
    assert_eq!(attached.source, selected);
    assert_eq!(attached.label, "L2–2 · script.js");
    assert_eq!(attached.relative, "assets/script.js");
    assert_eq!(attached.index(&state), Ok(0));

    select(&mut state, "after-private");
    let request = messages(&state, "Explain this.");
    assert_eq!(request.len(), 2);
    assert_eq!(request[1], ("user".into(), format!("Explain this.\n\nAttached source (assets/script.js, L2–2 · script.js)\n{selected}")));
    assert!(!request.iter().any(|(_, text)| text.contains("private") || text.contains("other.js")));
    assert!(fs::read_to_string(path).unwrap().contains("'old'"));
    assert!(action(&mut state, "AgentCodeDetach_0"));
    assert_eq!(messages(&state, "Explain this.")[1], ("user".into(), "Explain this.".into()));
}

#[test]
fn requires_a_smaller_selection_when_the_whole_buffer_exceeds_the_context_limit() {
    let source = "x".repeat(CONTEXT_LIMIT + 1);
    let (_stage, mut state, _) = editor(&source);
    attach(&mut state);
    assert!(state.agent.ui.code.context.is_empty());
    assert!(state.agent.ui.status.contains("64 KiB"));
    select(&mut state, "xxx");
    attach(&mut state);
    assert_eq!(state.agent.ui.code.context.first().unwrap().source, "xxx");
}

#[test]
fn sends_recent_turns_after_opt_in_and_respects_the_history_size_limit() {
    let mut state = EditorState::default();
    turn(&mut state, TurnRole::User, "old local conversation");
    state.agent.ui.code.history_start = state.agent.orchestrator.sessions.active().turns.len();
    turn(&mut state, TurnRole::System, "local status");
    for i in 0..11 { turn(&mut state, if i % 2 == 0 { TurnRole::Assistant } else { TurnRole::User }, &format!("remote {i}")); }

    let request = messages(&state, "new question");
    let expected: Vec<(String, String)> = (1..11).map(|i| ((if i % 2 == 0 { "assistant" } else { "user" }).to_owned(), format!("remote {i}"))).collect();
    assert_eq!(&request[1..11], expected.as_slice());
    assert_eq!(request[11], ("user".into(), "new question".into()));
    assert_eq!(request.len(), 12);

    turn(&mut state, TurnRole::Assistant, &"x".repeat(32 * 1024));
    turn(&mut state, TurnRole::User, "latest remote turn");
    turn(&mut state, TurnRole::System, "model error details");
    let request = messages(&state, "next question");
    assert_eq!(&request[1..], &[("user".into(), "latest remote turn".into()), ("user".into(), "next question".into())]);
}

#[test]
fn accepts_one_complete_fence_and_preserves_crlf_and_final_newline() {
    let source = "keep\r\nold\r\n";
    let (_stage, mut state, _) = editor(source);
    attach(&mut state);
    let target = state.agent.ui.code.context.first().unwrap();
    assert!(target.label.starts_with("file · "));
    let reply = "Change one line.\n```js\nkeep\nnew\n```\nExplanation.";
    let replaced = replacement(reply, source).unwrap();
    assert_eq!(replaced, "keep\r\nnew\r\n");
    assert_eq!(replacement(reply, "keep\r\nold").unwrap(), "keep\r\nnew");
    let prepare = |text| Change::prepare(&state, vec![(0, text)], None);
    let proposal = prepare(replaced).unwrap().pop().unwrap();
    assert_eq!((proposal.diff.added, proposal.diff.removed), (1, 1));
    assert_eq!(proposal.diff.hunks, [1]);
    assert!(prepare(source.to_owned()).unwrap().is_empty());
    assert!(prepare("bad\0data".to_owned()).is_err());
    assert!(prepare("x".repeat(CONTEXT_LIMIT + 1)).is_err());

    for ambiguous in ["plain explanation", "```js\nmissing close", "```js\n```", "```diff\n-old\n+new\n```", "```patch\nnew\n```", "```js extra\nnew\n```", "```js\nnew\n```\n```js\nmore\n```"] {
        assert!(replacement(ambiguous, source).is_none(), "accepted {ambiguous}");
    }
}

#[test]
fn approval_edits_only_the_selected_buffer_range_and_can_be_undone() {
    let source = "// keep\r\nconst n = 1;\r\n// keep too\r\n";
    let (_stage, mut state, path) = editor(source);
    select(&mut state, "const n = 1;");
    attach(&mut state);
    let id = propose(&mut state, "const n = 2;");
    assert_eq!(state.code.docs[0].buffer.text, source);
    assert!(action(&mut state, "AgentCodeApply_wrong"));
    assert!(!state.agent.ui.code.changes.is_empty());

    let apply_name = format!("AgentCodeApply_{id}");
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Ask;
    assert!(action(&mut state, &apply_name));
    assert_eq!(state.code.docs[0].buffer.text, source);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    assert!(action(&mut state, &apply_name));
    assert!(state.agent.ui.code.changes.is_empty());
    assert!(state.agent.ui.code.context.is_empty());
    let doc = &mut state.code.docs[0];
    assert_eq!(doc.buffer.text, "// keep\r\nconst n = 2;\r\n// keep too\r\n");
    assert!(doc.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    doc.buffer.undo();
    assert_eq!(doc.buffer.text, source);
    assert!(!doc.dirty());
}

#[test]
fn stale_review_refuses_to_override_buffer_changes_and_can_be_discarded() {
    let source = "const n = 1;\n";
    let (_stage, mut state, path) = editor(source);
    attach(&mut state);
    let id = propose(&mut state, "const n = 2;\n");
    let buffer = &mut state.code.current().unwrap().buffer;
    buffer.set(0, false);
    buffer.insert("// manual edit\n");

    assert!(action(&mut state, &format!("AgentCodeApply_{id}")));
    assert!(state.agent.ui.status.contains("Code changed"));
    assert!(!state.agent.ui.code.changes.is_empty());
    assert!(action(&mut state, &format!("AgentCodeReject_{id}")));
    assert!(state.agent.ui.code.changes.is_empty());
    assert!(state.agent.ui.code.context.is_empty());
    assert_eq!(state.code.docs[0].buffer.text, "// manual edit\nconst n = 1;\n");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn opening_another_session_resets_source_preview_and_history_boundary() {
    let source = "const n = 1;\n";
    let (_stage, mut state, _) = editor(source);
    let first = state.agent.orchestrator.sessions.active_id.clone();
    turn(&mut state, TurnRole::User, "existing chat turn");
    state.agent.ui.code.history_start = state.agent.orchestrator.sessions.active().turns.len();
    state.agent.ui.code.setup = true;
    attach(&mut state);
    let stale_id = propose(&mut state, "const n = 2;\n");

    state.open_agent_session(None);
    assert_ne!(state.agent.orchestrator.sessions.active_id, first);
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
    assert!(state.agent.ui.code.context.is_empty());
    assert!(state.agent.ui.code.changes.is_empty());
    assert!(!state.agent.ui.code.setup);
    assert_eq!(state.agent.ui.code.history_start, 0);
    assert!(submit(&mut state, "/perf").is_none());

    state.open_agent_session(Some(&first));
    assert_eq!(state.agent.orchestrator.sessions.active().turns[0].content, "existing chat turn");
    assert!(state.agent.ui.code.context.is_empty());
    assert!(state.agent.ui.code.changes.is_empty());
    assert!(action(&mut state, &format!("AgentCodeApply_{stale_id}")));
    assert_eq!(state.code.docs[0].buffer.text, source);
}

#[test]
fn numbered_replacements_are_bound_to_explicit_attachments_and_fail_closed() {
    let sources = ["one\r\n", "two"];
    let first = "```ts file=1\nONE\n```";
    let second = "```js file=2\nTWO\n```";
    assert_eq!(replacements(&format!("{second}\n{first}"), &sources).unwrap(), [(1, "TWO".into()), (0, "ONE\r\n".into())]);
    for bad in [first, "```ts file=0\nzero\n```", "```ts file=3\nthird\n```", "```ts file=../a.ts\nother\n```", "```ts\nunknown\n```", "```ts file=2\nunfinished"] {
        assert!(replacements(&format!("{first}\n{bad}"), &sources).is_none());
    }
}

#[test]
fn selection_diff_shows_complete_lines_locally_and_preserves_surrounding_text() {
    let source = "// private\nconst message = '旧';\n// after\n";
    let (_stage, mut state, path) = editor(source);
    select(&mut state, "旧");
    attach(&mut state);
    let id = propose(&mut state, "新");
    let rows = &state.agent.ui.code.changes[0].diff.rows;
    assert_eq!(rows[1].text, "const message = '旧';");
    assert_eq!(rows[2].text, "const message = '新';");
    assert_eq!((rows[1].old, rows[2].new), (Some(2), Some(2)));
    assert!(action(&mut state, &format!("AgentCodeOpen_{id}")));
    assert_eq!(current(&state).unwrap().id, id);
    assert!(action(&mut state, &format!("AgentCodeReject_{id}")));
    assert_eq!(state.code.docs[0].buffer.selected(), "旧");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn pending_changes_accumulate_across_turns_and_old_actions_cannot_target_a_new_proposal() {
    let (_stage, mut state, first) = editor("first  \n");
    attach(&mut state);
    let stale = propose(&mut state, "first\n");
    action(&mut state, &format!("AgentCodeReject_{stale}"));
    attach(&mut state);
    let id = propose(&mut state, "first\n");
    let second = state.assets_root.join("second.js");
    fs::write(&second, "second  \n").unwrap();
    attach_file(&mut state, &second);
    submit(&mut state, "/fix").unwrap().unwrap();
    assert_eq!(state.agent.ui.code.changes.len(), 2);
    action(&mut state, &format!("AgentCodeApply_{stale}"));
    assert_eq!(state.code.docs[0].buffer.text, "first  \n");
    action(&mut state, &format!("AgentCodeApply_{id}"));
    assert_eq!(state.code.docs[state.code.active].path, first);
    assert_eq!(state.code.docs[0].buffer.text, "first\n");
    assert_eq!(state.agent.ui.code.changes.len(), 1);
    assert_eq!(state.agent.ui.code.changes[0].target.path, second);
}

#[test]
fn jumps_to_the_changed_column_of_a_long_line_and_keeps_model_code_out_of_history() {
    let prefix = "世界".repeat(48);
    let source = format!("one\nkeep\n{prefix}old\n");
    let (_stage, mut state, _) = editor(&source);
    attach(&mut state);
    let answer = format!("Review both changes.\n```js\nONE\nkeep\n{prefix}new\n```\nEnd.");
    let edits = replacements(&answer, &[&source]).unwrap();
    finish(&mut state, answer.clone(), edits, None);
    let turn = state.agent.orchestrator.sessions.active().turns.last().unwrap();
    assert_eq!(turn.content, "Review both changes.\nEnd.");
    assert_eq!(state.agent.ui.code.original_reply, Some((turn.id, answer)));
    let change = &mut state.agent.ui.code.changes[0];
    change.navigate(false, (10, 40));
    assert_eq!(change.hunk, 1);
    assert!(change.left <= 192 && change.left + 40 >= 195);
    change.navigate(true, (10, 40));
    assert_eq!((change.hunk, change.left), (0, 0));
}

#[test]
fn editing_while_a_reply_is_in_flight_keeps_the_user_buffer() {
    let (_stage, mut state, _) = editor("before");
    attach(&mut state);
    select(&mut state, "before");
    state.code.current().unwrap().buffer.insert("manual");
    finish(&mut state, "```js\nproposal\n```".into(), vec![(0, "proposal".into())], None);
    assert!(state.agent.ui.code.changes.is_empty());
    assert!(state.agent.ui.status.contains("Code changed"));
    assert_eq!(state.code.docs[0].buffer.text, "manual");
}

#[test]
fn one_stale_attachment_blocks_the_entire_reply_including_edits_to_other_files() {
    for replace_both in [false, true] {
        let (_stage, mut state, first) = editor("one");
        let second = state.assets_root.join("second.js");
        fs::write(&second, "two").unwrap();
        attach(&mut state);
        attach_file(&mut state, &second);
        state.agent.draft = "next draft".into();
        let mut answer = "Proposed.\n```js file=1\nONE\n```".to_owned();
        if replace_both { answer.push_str("\n```js file=2\nTWO\n```"); }
        let edits = replacements(&answer, &["one", "two"]).unwrap();
        fs::write(&second, "external").unwrap();
        finish(&mut state, answer.clone(), edits, None);
        let turn = state.agent.orchestrator.sessions.active().turns.last().unwrap();
        assert_eq!(turn.content, "Proposed.");
        assert_eq!(state.agent.ui.code.original_reply, Some((turn.id, answer)));
        assert!(state.agent.ui.status.contains("No changes queued"));
        assert!(state.agent.ui.code.changes.is_empty());
        assert_eq!(state.agent.ui.code.context.len(), 2);
        assert_eq!(state.agent.draft, "next draft");
        assert_eq!(state.code.docs.len(), 1);
        assert_eq!(state.code.docs[0].buffer.text, "one");
        assert_eq!(fs::read_to_string(first).unwrap(), "one");
        assert_eq!(fs::read_to_string(second).unwrap(), "external");
    }
}

#[test]
fn review_rechecks_open_disk_and_unchanged_context_before_file_or_hunk_apply() {
    for stale_target in [false, true] {
        let (_stage, mut state, first) = editor("a\nkeep\nb");
        let second = state.assets_root.join("second.js");
        fs::write(&second, "two").unwrap();
        attach(&mut state);
        attach_file(&mut state, &second);
        let id = propose(&mut state, "A\nkeep\nB");
        action(&mut state, &format!("AgentCodeOpen_{id}"));
        fs::write(if stale_target { &first } else { &second }, "external").unwrap();
        decide_hunk(&mut state, &id, 0, true);
        decide(&mut state, &id, true);
        assert!(!state.agent.ui.status.is_empty());
        assert_eq!(current(&state).unwrap().id, id);
        assert_eq!(state.code.docs[0].buffer.text, "a\nkeep\nb");
        decide(&mut state, &id, false);
        assert!(state.agent.ui.code.changes.is_empty());
    }
}

#[test]
fn local_fix_accepts_files_in_reverse_order_and_undo_stays_in_each_draft() {
    let (_stage, mut state, first) = editor("one  \n");
    let second = state.assets_root.join("second.js");
    fs::write(&second, "two  \n").unwrap();
    attach(&mut state);
    attach_file(&mut state, &second);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    submit(&mut state, "/fix").unwrap().unwrap();
    let ids: Vec<_> = state.agent.ui.code.changes.iter().map(|change| change.id.clone()).collect();
    assert_eq!(ids.len(), 2);
    for id in ids.iter().rev() { decide(&mut state, id, true); }
    assert!(state.agent.ui.code.changes.is_empty());
    for (index, path, text) in [(0, first, "one"), (1, second, "two")] {
        let doc = &mut state.code.docs[index];
        assert_eq!(doc.buffer.text, format!("{text}\n"));
        assert!(doc.dirty());
        doc.buffer.undo();
        assert_eq!(doc.buffer.text, fs::read_to_string(path).unwrap());
    }
}

#[test]
fn accepting_one_hunk_rebases_only_its_group_and_later_manual_edits_still_block_apply() {
    let (_stage, mut state, first) = editor("a\nkeep\nb");
    let second = state.assets_root.join("second.js");
    fs::write(&second, "two").unwrap();
    attach(&mut state);
    attach_file(&mut state, &second);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    finish(&mut state, "Review.".into(), vec![(0, "A\nkeep\nB".into()), (1, "TWO".into())], None);
    let a = state.agent.ui.code.changes[0].id.clone();
    let b = state.agent.ui.code.changes[1].id.clone();
    action(&mut state, &format!("AgentCodeOpen_{a}"));
    decide_hunk(&mut state, &a, 0, true);
    let remaining = current(&state).unwrap().id.clone();
    assert_ne!(a, remaining);
    assert_eq!(state.code.docs[0].buffer.text, "A\nkeep\nb");
    decide(&mut state, &b, true);
    assert_eq!(state.code.docs[1].buffer.text, "TWO");
    state.code.docs[1].buffer.insert("manual");
    decide(&mut state, &remaining, true);
    assert_eq!(state.code.docs[0].buffer.text, "A\nkeep\nb");
    assert_eq!(state.agent.ui.code.changes.len(), 1);
    assert_eq!(fs::read_to_string(first).unwrap(), "a\nkeep\nb");
    assert_eq!(fs::read_to_string(second).unwrap(), "two");
}

fn review_edits(state: &mut EditorState, replacement: &str) -> String {
    attach(state);
    let id = propose(state, replacement);
    assert!(action(state, &format!("AgentCodeOpen_{id}")));
    id
}

#[test]
fn hunk_decisions_rebase_a_crlf_selection_and_undo_each_accept_separately() {
    let before = "// head\r\nlet 旧 = 1;\r\nkeep();\r\nremove();\r\nstay();\r\nend(旧);\r\n// tail";
    let (_stage, mut state, path) = editor(before);
    select(&mut state, "旧 = 1;\r\nkeep();\r\nremove();\r\nstay();\r\nend(旧");
    let id = review_edits(&mut state, "新 = 1;\r\ninsert();\r\nkeep();\r\nstay();\r\nend(新");
    assert_eq!(current(&state).unwrap().diff.hunks.len(), 3);
    decide_hunk(&mut state, &id, 0, true);
    let first = before.replace("旧 = 1;", "新 = 1;\r\ninsert();");
    assert_eq!(state.code.docs[0].buffer.text, first);
    let next = current(&state).unwrap();
    assert_eq!((next.diff.added, next.diff.removed), (1, 2));
    let second = next.id.clone();
    decide_hunk(&mut state, &id, 0, true);
    decide_hunk(&mut state, &second, 2, false);
    assert_eq!(current(&state).unwrap().id, second);
    decide_hunk(&mut state, &second, 0, false);
    assert_eq!(state.code.docs[0].buffer.text, first);
    let last = current(&state).unwrap().id.clone();
    decide(&mut state, &last, true);
    assert!(current(&state).is_none());
    let buffer = &mut state.code.docs[0].buffer;
    assert_eq!(buffer.text, first.replace("end(旧)", "end(新)"));
    buffer.undo();
    assert_eq!(buffer.text, first);
    buffer.undo();
    assert_eq!(buffer.text, before);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
}

#[test]
fn accepting_one_sided_hunks_preserves_the_last_line_and_does_not_resurrect_rejections() {
    for (before, after, partial) in [
        ("first\nkeep\nlast", "FIRST\nkeep", "first\nkeep"),
        ("first\nkeep", "FIRST\nkeep\nlast", "first\nkeep\nlast"),
        ("first\nkeep\nlast\n", "FIRST\nkeep\n", "first\nkeep\n"),
        ("first\nkeep\n", "FIRST\nkeep\nlast\n", "first\nkeep\nlast\n"),
    ] {
        let (_stage, mut state, _) = editor(before);
        let id = review_edits(&mut state, after);
        decide_hunk(&mut state, &id, 1, true);
        assert_eq!(state.code.docs[0].buffer.text, partial);
        let last = current(&state).unwrap().id.clone();
        decide(&mut state, &last, false);
        assert_eq!(state.code.docs[0].buffer.text, partial);
        assert!(state.agent.ui.code.changes.is_empty());
    }
}

#[test]
fn block_actions_do_not_override_play_mode_or_a_newer_buffer() {
    let before = "a\nkeep\nb";
    let (_stage, mut state, _) = editor(before);
    let id = review_edits(&mut state, "A\nkeep\nB");
    state.is_playing = true;
    decide_hunk(&mut state, &id, 1, true);
    assert_eq!(state.code.docs[0].buffer.text, before);
    state.is_playing = false;
    state.code.docs[0].buffer.insert("manual ");
    decide_hunk(&mut state, &id, 0, true);
    assert_eq!(state.code.docs[0].buffer.text, format!("manual {before}"));
    assert_eq!(current(&state).unwrap().id, id);
    assert!(state.agent.ui.status.contains("Code changed"));
}

#[test]
fn copilot_file_suggestion_tracks_selection_without_attaching_or_sending() {
    let (_stage, mut state, _) = editor("一行\n二行\n三行\n");
    assert_eq!(context_label(&state).as_deref(), Some("script.js"));
    select(&mut state, "一行\n二行\n");
    assert_eq!(context_label(&state).as_deref(), Some("script.js:1–2"));
    assert!(state.agent.ui.code.context.is_empty());
    assert_eq!(messages(&state, "Hi")[1].1, "Hi");
    attach(&mut state);
    select(&mut state, "三行");
    assert_eq!(context_label(&state).as_deref(), Some("script.js:3"));
    assert_eq!(state.agent.ui.code.context[0].source, "一行\n二行\n");
}

#[test]
fn copilot_catalog_is_explicit_and_never_falls_back_to_local_scene_actions() {
    let mut state = EditorState::default();
    state.agent.draft = "unsent".into();
    state.agent.ui.code.copilot = Some(Default::default());
    providers::discovered(&mut state, Err("Sign in".into()));
    assert!(copilot_enabled(&state));
    assert!(copilot_models(&state).is_empty());
    assert!(submit(&mut state, "/scene spawn cube").unwrap().is_err());
    assert!(submit(&mut state, "/spawn cube").unwrap().is_err());
    assert!(!state.agent_busy());
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
    let models = ["First", "Second"].into_iter().map(|name| me_agent::code_chat::copilot::Model { name: name.into(), id: name.to_lowercase() }).collect();
    providers::discovered(&mut state, Ok(models));
    assert_eq!(copilot_label(&state), "First");
    assert!(action(&mut state, "AgentSelectModel_1"));
    assert!(action(&mut state, "AgentSelectModel_2"));
    assert!(action(&mut state, "AgentSelectModel_bad"));
    assert_eq!(copilot_label(&state), "Second");
    assert_eq!(copilot_models(&state)[1].id, "second");
    turn(&mut state, TurnRole::User, "private remote discussion");
    assert!(action(&mut state, "AgentUseLocal"));
    assert!(!copilot_enabled(&state));
    assert!(copilot_models(&state).is_empty());
    assert_eq!(messages(&state, "next").len(), 2);
    assert_eq!(state.agent.draft, "unsent");
}

#[test]
fn copilot_history_never_starts_with_a_truncated_assistant_reply() {
    let mut state = EditorState::default();
    state.agent.ui.code.copilot = Some(Default::default());
    turn(&mut state, TurnRole::User, &"a".repeat(32 * 1024));
    turn(&mut state, TurnRole::Assistant, "orphan");
    turn(&mut state, TurnRole::User, "recent");
    turn(&mut state, TurnRole::Assistant, "reply");
    let request = messages(&state, "next");
    assert_eq!(request.iter().skip(1).map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["recent", "reply", "next"]);
}

#[test]
fn copilot_paste_preserves_lines_and_replaces_reversed_unicode_selection() {
    let mut state = EditorState::default();
    insert_prompt(&mut state, "a\r\n中文\rb\tc\u{0}");
    assert_eq!(state.agent.draft, "a\n中文\nb\tc");
    place_prompt(&mut state, "a\n中文".len(), false, false);
    place_prompt(&mut state, 2, true, false);
    assert_eq!(prompt_selection(&state), (2, 8));
    insert_prompt(&mut state, "替代");
    assert_eq!(state.agent.draft, "a\n替代\nb\tc");
    insert_prompt(&mut state, &"x".repeat(CONTEXT_LIMIT));
    assert!(state.agent.ui.status.contains("64 KiB"));
    assert_eq!(state.agent.draft, "a\n替代\nb\tc");
}

#[test]
fn copilot_model_menu_pages_select_by_id_and_reopen_at_the_current_model() {
    let mut state = EditorState::default();
    state.agent.draft = "请保留草稿".into();
    state.agent.ui.code.copilot = Some(Default::default());
    let models = (0..13).map(|i| me_agent::code_chat::copilot::Model { id: format!("id-{i}"), name: format!("Model {i}") }).collect();
    providers::discovered(&mut state, Ok(models));
    let mut app = me_app::App::new();
    for id in ["AgentModelBtn", "AgentNextModels", "AgentNextModels", "AgentSelectModel_12", "AgentModelBtn", "AgentPreviousModels", "AgentProviders", "AgentUseLocal"] {
        let mut tree = me_ui::UiTree::new();
        let panel = crate::agent_panel::build_docked_chat_panel(&mut tree, &state, 228.0, 420.0);
        tree.set_root(panel);
        tree.compute_layout(228.0, 420.0);
        let rect = crate::controls_ctx::find_named_rect(&tree, id).expect(id);
        let hit = crate::controls_ctx::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        assert_eq!(hit, id);
        crate::control_actions::route_dynamic_click(id, false, &mut state, &mut app, None);
        if id == "AgentSelectModel_12" {
            assert_eq!(copilot_index(&state), Some(12));
            assert_eq!(copilot_label(&state), "Model 12");
        }
        assert!(!state.agent_busy());
        assert_eq!(state.agent.draft, "请保留草稿");
    }
    assert!(!copilot_enabled(&state));
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
}
