use serde::{Deserialize, Serialize};
use winit::keyboard::{KeyCode, ModifiersState};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Shortcut { Save, Play, Maximize, QuickSearch, Pause, Step, Scene, Game, Inspector, Hierarchy, Project, Timeline, Profiler, FrameDebugger, Animator, Console, ClosePanel }

pub(in crate::external_project_ui) struct Entry {
    pub action: Shortcut,
    pub setting: &'static str,
    pub label: &'static str,
    pub command: Option<&'static str>,
    key: KeyCode,
    modifiers: ModifiersState,
    chord: &'static str,
}

const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const ALT: ModifiersState = ModifiersState::ALT;

impl Shortcut {
    pub(in crate::external_project_ui) const ALL: [Entry; 17] = {
        use KeyCode::*;
        use Shortcut::*;
        [
            Entry::new(Save, "PrefSaveShortcut", "Save Scene", Some("SaveSceneBtn"), KeyS, CTRL, "Ctrl+S"),
            Entry::new(Play, "PrefPlayShortcut", "Play / Stop", Some("PlayButton"), KeyP, CTRL, "Ctrl+P"),
            Entry::new(Maximize, "PrefMaximizeShortcut", "Maximize Active Panel", Some("Win_MaximizeActivePanel"), Space, SHIFT, "Shift+Space"),
            Entry::new(QuickSearch, "PrefQuickSearchShortcut", "Quick Search", None, KeyK, CTRL, "Ctrl+K"),
            Entry::new(Shortcut::Pause, "PrefPauseShortcut", "Pause / Resume", Some("PauseButton"), KeyP, CTRL.union(SHIFT), "Ctrl+Shift+P"),
            Entry::new(Step, "PrefStepShortcut", "Step Frame", Some("StepButton"), KeyP, CTRL.union(ALT), "Ctrl+Alt+P"),
            Entry::new(Scene, "PrefSceneShortcut", "Open Scene Panel", Some("Win_Scene"), Digit1, CTRL, "Ctrl+1"),
            Entry::new(Game, "PrefGameShortcut", "Open Game Panel", Some("Win_Game"), Digit2, CTRL, "Ctrl+2"),
            Entry::new(Inspector, "PrefInspectorShortcut", "Open Inspector", Some("Win_Inspector"), Digit3, CTRL, "Ctrl+3"),
            Entry::new(Hierarchy, "PrefHierarchyShortcut", "Open Hierarchy", Some("Win_Hierarchy"), Digit4, CTRL, "Ctrl+4"),
            Entry::new(Project, "PrefProjectShortcut", "Open Project Panel", Some("Win_Project"), Digit5, CTRL, "Ctrl+5"),
            Entry::new(Timeline, "PrefTimelineShortcut", "Open Timeline", Some("Win_Timeline"), Digit6, CTRL, "Ctrl+6"),
            Entry::new(Profiler, "PrefProfilerShortcut", "Open Profiler", Some("Win_Profiler"), Digit7, CTRL, "Ctrl+7"),
            Entry::new(FrameDebugger, "PrefFrameDebuggerShortcut", "Open Frame Debugger", Some("Win_FrameDebugger"), Digit8, CTRL, "Ctrl+8"),
            Entry::new(Animator, "PrefAnimatorShortcut", "Open Animator", Some("Win_Animator"), Digit9, CTRL, "Ctrl+9"),
            Entry::new(Console, "PrefConsoleShortcut", "Open Console", Some("Win_Console"), KeyC, CTRL.union(SHIFT), "Ctrl+Shift+C"),
            Entry::new(ClosePanel, "PrefClosePanelShortcut", "Close Active Panel", None, KeyW, CTRL, "Ctrl+W"),
        ]
    };

    pub(crate) fn default_chord(self) -> &'static str { Self::ALL[self as usize].chord }

    pub(crate) fn default_binding(self) -> (KeyCode, ModifiersState) {
        let entry = &Self::ALL[self as usize];
        (entry.key, entry.modifiers)
    }

    pub(crate) fn commands() -> impl Iterator<Item = (Self, &'static str, &'static str)> {
        Self::ALL.iter().filter_map(|entry| Some((entry.action, entry.command?, entry.label)))
    }
}

impl Entry {
    const fn new(action: Shortcut, setting: &'static str, label: &'static str, command: Option<&'static str>, key: KeyCode, modifiers: ModifiersState, chord: &'static str) -> Self {
        Self { action, setting, label, command, key, modifiers, chord }
    }
}
