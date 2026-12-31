use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, mpsc::{self, Receiver, TryRecvError, TrySendError}},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

use crate::{kit, state::{ConsoleEntry, EditorState, FocusedInput}, theme_ext::pk};

mod adb;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Source { #[default] All, Editor, Script, Player }

impl Source {
    pub(crate) fn label(self) -> &'static str {
        match self { Self::All => "All Sources", Self::Editor => "Editor", Self::Script => "Script", Self::Player => "Player" }
    }

    fn next(self) -> Self {
        match self { Self::All => Self::Editor, Self::Editor => Self::Script, Self::Script => Self::Player, Self::Player => Self::All }
    }
}

impl ConsoleEntry {
    pub(crate) fn source(&self) -> Source {
        if self.player_target.is_some() { Source::Player }
        else if self.origin.is_some() { Source::Script }
        else { Source::Editor }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) regex: bool,
    pub(crate) source: Source,
    pub(crate) path: String,
    show_player: bool,
    player: Option<Subscription>,
    player_status: String,
}

struct Subscription {
    _guard: Option<Arc<()>>,
    adb: Option<adb::Logcat>,
    events: Receiver<Result<Vec<Record>, String>>,
}

#[derive(Debug)]
struct Record { time: String, level: &'static str, target: String, message: String }

fn parse(line: String) -> Option<Record> {
    let (time, rest) = line.strip_prefix('[')?.split_once("] ")?;
    let (level, rest) = rest.split_once(' ')?;
    let (target, message) = rest.split_once(": ")?;
    let level = match level { "ERROR" | "ERR" => "ERR", "WARN" => "WARN", _ => "INFO" };
    Some(Record { time: time.into(), level, target: target.into(), message: message.into() })
}

#[derive(Default)]
struct Tail { offset: Option<u64> }

impl Tail {
    fn read(&mut self, path: &Path) -> io::Result<Vec<Record>> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let from = self.offset.filter(|&offset| offset <= length).unwrap_or_else(|| length.saturating_sub(1024 * 1024));
        file.seek(SeekFrom::Start(from))?;
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        if from != 0 && self.offset != Some(from) { reader.read_until(b'\n', &mut line)?; }
        self.offset = Some(reader.stream_position()?);
        let mut records = Vec::new();
        for _ in 0..4096 {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 || !line.ends_with(b"\n") { break; }
            self.offset = Some(self.offset.unwrap_or(0) + line.len() as u64);
            let line = String::from_utf8_lossy(&line);
            if let Some(record) = parse(line.trim_end_matches(['\r', '\n']).into()) {
                records.push(record);
                if records.len() == 256 { break; }
            }
        }
        Ok(records)
    }
}

impl Subscription {
    fn start(path: PathBuf) -> io::Result<Self> {
        let guard = Arc::new(());
        let alive = Arc::downgrade(&guard);
        let (send, events) = mpsc::sync_channel(2);
        std::thread::Builder::new().name("player-log".into()).spawn(move || {
            let mut tail = Tail::default();
            let mut last_error = None;
            let mut announced = false;
            let mut pending = None;
            while alive.strong_count() > 0 {
                if pending.is_none() {
                    match tail.read(&path) {
                        Ok(records) if !announced || !records.is_empty() || last_error.is_some() => {
                            announced = true;
                            pending = Some(Ok(records));
                            last_error = None;
                        }
                        Err(err) => {
                            let message = format!("Waiting for {} ({err})", path.display());
                            if last_error.as_ref() != Some(&message) { last_error = Some(message.clone()); pending = Some(Err(message)); }
                        }
                        _ => {}
                    }
                }
                if let Some(result) = pending.take() {
                    match send.try_send(result) {
                        Ok(()) => {}
                        Err(TrySendError::Full(result)) => pending = Some(result),
                        Err(TrySendError::Disconnected(_)) => break,
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })?;
        Ok(Self { _guard: Some(guard), adb: None, events })
    }
}

pub(crate) fn poll(state: &mut EditorState) -> bool {
    let mut changed = false;
    for _ in 0..256 {
        let Some(player) = &state.console_io.player else { break; };
        match player.events.try_recv() {
            Ok(Ok(records)) => {
                state.console_io.player_status = "Following Player log".into();
                for Record { time, level, target, message } in records { state.push_player_console(time, level, target, message); }
                changed = true;
            }
            Ok(Err(error)) => { state.console_io.player_status = error; changed = true; }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                state.console_io.player_status = if player.adb.is_some() { "ADB logcat stopped. Check the device serial and USB debugging.".into() }
                    else { "Player log reader stopped".into() };
                state.console_io.player = None;
                changed = true;
            }
        }
    }
    changed
}

pub(super) fn set_path_focus(state: &mut EditorState) {
    state.focus_panel = crate::state::FocusPanel::Console;
    state.focused_input = FocusedInput::ConsolePath;
    state.ime_preedit.clear();
}

pub(super) fn command(state: &mut EditorState, id: &str) -> bool {
    let io = &mut state.console_io;
    match id {
        "ConsoleRegexBtn" => io.regex = !io.regex,
        "ConsoleSourceBtn" => io.source = io.source.next(),
        "ConsolePlayerBtn" => { io.show_player = !io.show_player; }
        "ConsolePathInput" => { set_path_focus(state); return true; }
        "ConsolePlayerLocalBtn" => {
            if let Some(path) = me_base::telemetry::player_log_path() { io.path = path.to_string_lossy().into_owned(); }
            else { io.player_status = "No local Player log found".into(); return true; }
            connect(io);
        }
        "ConsolePlayerConnectBtn" => {
            if io.player.take().is_some() { io.player_status = "Player log disconnected".into(); }
            else { connect(io); }
        }
        "ConsoleExportBtn" => {
            let result = export(state);
            state.status_message = match result {
                Ok((path, count)) => format!("Exported {count} Console entries to {}", path.display()),
                Err(err) => format!("Could not export Console entries ({err})"),
            };
        }
        _ => return false,
    }
    super::input::focus_list(state);
    if matches!(id, "ConsoleRegexBtn" | "ConsoleSourceBtn") { super::reset_scroll(state); }
    true
}

pub(super) fn connect(io: &mut State) {
    let path = io.path.trim().trim_matches('"');
    if path.is_empty() { io.player_status = "Enter a Player log path or adb://SERIAL".into(); return; }
    let result = if let Some(serial) = path.strip_prefix("adb://") { adb::subscribe(serial) } else { Subscription::start(path.into()) };
    match result {
        Ok(player) => { io.player = Some(player); io.player_status = "Reading Player log…".into(); }
        Err(err) => { io.player_status = format!("Could not start the Player log reader ({err})"); }
    }
}

fn export(state: &EditorState) -> io::Result<(PathBuf, usize)> {
    let filter = super::Filter::new(state);
    if let Err(err) = &filter.regex { return Err(io::Error::new(io::ErrorKind::InvalidInput, err.to_string())); }
    let directory = std::env::temp_dir().join("MEgine");
    std::fs::create_dir_all(&directory)?;
    let epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = directory.join(format!("console-{epoch}.log"));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&path)?;
    let mut count = 0;
    for entry in state.console_logs.iter().filter(|entry| filter.matches(state, entry)) {
        let source = entry.source().label();
        let source = entry.player_target.as_ref().map_or_else(|| source.into(), |target| format!("{source}/{target}"));
        writeln!(file, "[{}] {} {}: {}", entry.time, entry.level, source, super::detail_text(entry))?;
        count += 1;
    }
    file.flush()?;
    Ok((path, count))
}

pub(super) fn toolbar(tree: &mut UiTree, state: &EditorState, toolbar: UiNodeId, width: f32) -> f32 {
    let io = &state.console_io;
    let compact = width < 330.0;
    let row = kit::row(tree, "ConsoleTools", super::BAR_H, 4.0, [4.0; 2]);
    for (id, label, icon, active) in [
        ("ConsoleRegexBtn", "Regex", ic::FILE_CODE_2, io.regex),
        ("ConsoleSourceBtn", io.source.label(), ic::FILTER, io.source != Source::All),
        ("ConsolePlayerBtn", "Player Logs", ic::TERMINAL, io.show_player),
        ("ConsoleExportBtn", "Export", ic::SAVE, false),
    ] {
        let width = if compact { 25.0 } else { super::flat_toolbar_btn_width(label) };
        let button = super::flat_toolbar_btn(tree, state, id, icon, (!compact).then_some(label), width, active, false);
        tree.get_mut(button).unwrap().accessible_label = Some(format!("{label}{}", if id == "ConsoleSourceBtn" { " (cycle log source)" } else { "" }));
        tree.add_child(row, button);
    }
    tree.add_child(toolbar, row);
    let mut height = super::BAR_H;
    if io.show_player {
        let row = kit::row(tree, "ConsolePlayerConnection", super::BAR_H, 4.0, [4.0; 2]);
        let search = kit::search_box(tree, "ConsolePathInput", &io.path, "Player .log path or adb://SERIAL", state.focused_input == FocusedInput::ConsolePath, &state.ime_preedit);
        let search_style = tree.get(search).unwrap().style;
        tree.set_style(search, me_ui::UiStyle { flex_grow: 1.0, width: Some(0.0), ..search_style });
        tree.add_child(row, search);
        for (id, label) in [("ConsolePlayerLocalBtn", "Local"), ("ConsolePlayerConnectBtn", if io.player.is_some() { "Disconnect" } else { "Connect" })] {
            let btn = super::flat_toolbar_btn(tree, state, id, ic::TERMINAL, Some(label), super::flat_toolbar_btn_width(label), false, false);
            tree.add_child(row, btn);
        }
        tree.add_child(toolbar, row);
        height += super::BAR_H;
        if !io.player_status.is_empty() {
            let status = kit::text_grow(tree, "ConsolePlayerStatus", &io.player_status, 11.0, pk::TEXT, FontKind::Sans);
            tree.add_child(toolbar, status);
            height += 18.0;
        }
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestFile(PathBuf);

    impl Drop for TestFile {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }

    #[test]
    fn console_export_applies_regex_source_and_severity_filters() {
        let mut state = EditorState::default();
        state.log("WARN", "Alpha Editor 11");
        state.push_player_console("123".into(), "WARN", "net::system".into(), "Alpha Player 42".into());
        state.push_player_console("124".into(), "INFO", "net::system".into(), "Alpha Player 43".into());
        state.push_player_console("125".into(), "WARN", "net::system".into(), "Beta Player 44".into());
        state.console_io.source = Source::Player;
        state.console_io.regex = true;
        state.console_show_info = false;
        state.console_search = r"^alpha.*\d{2}$".into();

        let (path, count) = export(&state).unwrap();
        let path = TestFile(path);
        assert_eq!(count, 1);
        let output = std::fs::read_to_string(&path.0).unwrap();
        assert_eq!(output.trim(), "[123] WARN Player/net::system: Alpha Player 42");
        state.console_search = "[".into();
        assert_eq!(export(&state).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }


    #[test]
    fn tail_reads_only_new_complete_player_records() {
        let epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = TestFile(std::env::temp_dir().join(format!("megine-player-test-{}-{epoch}.log", std::process::id())));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path.0).unwrap();
        let mut tail = Tail::default();
        writeln!(file, "[123] WARN gameplay::loop: 玩家").unwrap();
        write!(file, "[124] ERROR scripts: partial").unwrap();
        file.flush().unwrap();
        let first = tail.read(&path.0).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].target.as_str(), first[0].message.as_str()), ("gameplay::loop", "玩家"));
        writeln!(file, " line").unwrap();
        file.flush().unwrap();
        let second = tail.read(&path.0).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!((second[0].level, second[0].message.as_str()), ("ERR", "partial line"));
        assert!(tail.read(&path.0).unwrap().is_empty());
    }

    #[test]
    fn tail_drains_a_burst_across_polls_without_skipping_player_records() {
        let epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = TestFile(std::env::temp_dir().join(format!("megine-player-burst-{}-{epoch}.log", std::process::id())));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path.0).unwrap();
        for index in 0..600 { writeln!(file, "[123] INFO gameplay: {index}").unwrap(); }
        drop(file);

        let mut tail = Tail::default();
        let first = tail.read(&path.0).unwrap();
        assert_eq!(first.len(), 256);
        let records = first.into_iter().chain(tail.read(&path.0).unwrap()).chain(tail.read(&path.0).unwrap());
        let indices = records.map(|record| record.message.parse::<usize>().unwrap()).collect::<Vec<_>>();
        assert_eq!(indices, (0..600).collect::<Vec<_>>());
        assert!(tail.read(&path.0).unwrap().is_empty());
    }
}
