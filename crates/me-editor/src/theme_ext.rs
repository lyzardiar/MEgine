//! Cocos PinK × Unity design token palette (OLED obsidian + PinK / Cobalt / Mint)
//! plus IDE layout enums and Euler <-> Quaternion helpers.

use me_base::Quat;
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
pub enum RightTab {
    #[default]
    Inspector,
    Agent,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ConsoleFilter {
    #[default]
    All,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OpenMenu {
    #[default]
    None,
    File,
    Edit,
    Assets,
    GameObject,
    Component,
    Window,
    Help,
    Layout,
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

    /// Deep flat selection bar tint (matching the reference Hierarchy active row highlight).
    pub fn soft_tint(self) -> [f32; 4] {
        let c = self.color();
        [c[0] * 0.36 + 0.04, c[1] * 0.24 + 0.04, c[2] * 0.30 + 0.06, 1.0]
    }
}

/// Keeps our OLED obsidian + PinK color palette, tuned for crisp flush docked panels.
pub fn build_ide_theme(accent: AccentPreset) -> Theme {
    Theme {
        bg_canvas: [0.043, 0.047, 0.063, 1.0],   // #0B0C10 OLED obsidian base / 1px seams
        bg_panel: [0.075, 0.082, 0.106, 1.0],    // #13151B docked panel surface
        bg_surface: [0.106, 0.118, 0.153, 1.0],  // #1B1E27 elevated control / active tab
        border: [0.165, 0.184, 0.235, 1.0],      // #2A2F3C crisp 1px hairline
        accent: accent.color(),
        text_primary: [0.93, 0.94, 0.97, 1.0],
        text_muted: [0.54, 0.58, 0.67, 1.0],
        corner_radius: 4.0,
    }
}

pub fn quat_to_euler_deg(q: [f32; 4]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let sinr_cosp = 2.0 * (w * x + y * z);
    let cosr_cosp = 1.0 - 2.0 * (x * x + y * y);
    let roll = sinr_cosp.atan2(cosr_cosp);
    let sinp = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0);
    let pitch = sinp.asin();
    let siny_cosp = 2.0 * (w * z + x * y);
    let cosy_cosp = 1.0 - 2.0 * (y * y + z * z);
    let yaw = siny_cosp.atan2(cosy_cosp);
    [roll.to_degrees(), pitch.to_degrees(), yaw.to_degrees()]
}

pub fn euler_deg_to_quat(deg: [f32; 3]) -> [f32; 4] {
    let q = Quat::from_rotation_y(deg[1].to_radians())
        * Quat::from_rotation_x(deg[0].to_radians())
        * Quat::from_rotation_z(deg[2].to_radians());
    q.to_array()
}
