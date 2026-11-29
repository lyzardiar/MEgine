//! Cocos PinK × Unity design token palette (`PinK` rose-magenta, `Cobalt`, `Emerald`, `Light`).

use me_ui::Theme;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CenterTab {
    #[default]
    Scene,
    Game,
    Animator,
    Timeline,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OpenMenu {
    #[default]
    None,
    File,
    Edit,
    GameObject,
    Window,
    AddComponent,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RailTab {
    #[default]
    Scene,
    Assets,
    Console,
    Profiler,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccentPreset {
    #[default]
    Pink,
    Cobalt,
    Emerald,
}

impl AccentPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pink => "PinK",
            Self::Cobalt => "Cobalt",
            Self::Emerald => "Mint",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Pink => Self::Cobalt,
            Self::Cobalt => Self::Emerald,
            Self::Emerald => Self::Pink,
        }
    }

    pub fn color(self) -> [f32; 4] {
        match self {
            Self::Pink => [0.91, 0.24, 0.54, 1.0],    // Signature Cocos PinK #E83E8C
            Self::Cobalt => [0.23, 0.51, 0.96, 1.0],  // #3B82F6
            Self::Emerald => [0.06, 0.72, 0.51, 1.0], // #10B981
        }
    }

    pub fn soft_tint(self) -> [f32; 4] {
        let c = self.color();
        [c[0] * 0.28 + 0.08, c[1] * 0.28 + 0.08, c[2] * 0.28 + 0.10, 1.0]
    }
}

pub fn build_ide_theme(accent: AccentPreset) -> Theme {
    Theme {
        bg_canvas: [0.043, 0.047, 0.063, 1.0],   // #0B0C10 OLED obsidian base
        bg_panel: [0.075, 0.082, 0.106, 1.0],    // #13151B floating panel surface
        bg_surface: [0.106, 0.118, 0.153, 1.0],  // #1B1E27 elevated control surface
        border: [0.165, 0.184, 0.235, 1.0],      // #2A2F3C crisp 1px hairline
        accent: accent.color(),
        text_primary: [0.93, 0.94, 0.97, 1.0],
        text_muted: [0.54, 0.58, 0.67, 1.0],
        corner_radius: 7.0,
    }
}
