use super::{ConsoleEntry, EditorState};

impl EditorState {
    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.push_console(level, msg.into(), None, true);
    }

    pub(crate) fn push_console(&mut self, level: &'static str, message: String, origin: Option<me_script::ScriptLogOrigin>, auto_pause: bool) {
        let level = match level { "ERROR" => "ERR", "WARNING" => "WARN", other => other };
        self.status_message = message.clone();
        let t = self.started_at.elapsed();
        let secs = t.as_secs();
        let time = format!("{:02}:{:02}:{:02}.{:03}", secs / 3600, (secs / 60) % 60, secs % 60, t.subsec_millis());
        self.append_console(ConsoleEntry { time, level, message, origin, player_target: None });
        if auto_pause && level == "ERR" { self.pause_for_console_error(); }
    }

    pub(crate) fn push_player_console(&mut self, time: String, level: &'static str, target: String, message: String) {
        self.append_console(ConsoleEntry { time, level, message, origin: None, player_target: Some(target) });
    }

    fn append_console(&mut self, entry: ConsoleEntry) {
        if self.console_logs.len() >= 256 {
            self.console_logs.pop_front();
            if let Some(lookup) = &mut self.console_lookup {
                lookup.evict_first();
            }
            if let Some(index) = self.console_selected {
                self.console_selected = index.checked_sub(1);
                if self.console_selected.is_none() {
                    self.script_ui.console_detail_scroll = 0;
                }
            }
        }
        self.console_logs.push_back(entry);
        self.console_log_count += 1;
    }

    pub(crate) fn console_checkpoint(&self) -> u64 {
        self.console_log_count
    }

    /// Discard old history after an asynchronous start while retaining any newer messages.
    pub(crate) fn clear_console_before(&mut self, checkpoint: u64) {
        let retain = self.console_log_count.saturating_sub(checkpoint);
        let old = self.console_logs.len().saturating_sub(usize::try_from(retain).unwrap_or(usize::MAX));
        if old == 0 { return; }
        drop(self.console_logs.drain(..old));
        if self.console_logs.is_empty() {
            crate::console_panel::reset_scroll(self);
        } else if let Some(lookup) = &mut self.console_lookup {
            for _ in 0..old { lookup.evict_first(); }
        }
        if let Some(index) = self.console_selected {
            self.console_selected = index.checked_sub(old);
            if self.console_selected.is_none() { self.script_ui.console_detail_scroll = 0; }
        }
    }

    pub fn clear_console(&mut self) {
        self.console_logs.clear();
        crate::console_panel::reset_scroll(self);
        self.console_selected = None;
        self.status_message = "Console cleared".into();
    }

    pub(crate) fn pause_for_console_error(&mut self) {
        if !self.is_playing || !self.console_error_pause { return; }
        // Closing a frame capture must not undo an error pause.
        self.frame_debug_pause_override();
        self.set_play_paused(true);
        self.play_clock = None;
        self.release_game_input();
        self.console_pause_pending = true;
    }
}
