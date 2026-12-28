//! Native IME ownership and logical coordinates shared by Editor and Player.

#[cfg(feature = "winit")]
use winit::dpi::{LogicalPosition, LogicalSize};
#[cfg(feature = "winit")]
use winit::event::Ime;
#[cfg(feature = "winit")]
use winit::window::Window;

/// Associates a platform composition with the text control that received Enabled.
pub struct ImeSession<T>(Option<T>);

impl<T> Default for ImeSession<T> {
    fn default() -> Self { Self(None) }
}

#[cfg(feature = "winit")]
impl<T: Copy + PartialEq> ImeSession<T> {
    pub fn accepts(&mut self, focus: Option<T>, event: &Ime) -> bool {
        if *event == Ime::Enabled {
            self.0 = focus;
            return false;
        }
        if focus.is_none() || self.0 != focus { return false; }
        if *event == Ime::Disabled { self.0 = None; }
        true
    }
}

pub fn logical_candidate_area(physical: [f32; 4], dpi: f64) -> ([f64; 2], [f64; 2]) {
    let [x, y, width, height] = physical.map(f64::from);
    ([x / dpi, y / dpi], [(width / dpi).max(2.0), (height / dpi).max(16.0)])
}

#[cfg(feature = "winit")]
pub fn set_ime_cursor_area(window: &Window, ([x, y], [width, height]): ([f64; 2], [f64; 2])) {
    window.set_ime_cursor_area(LogicalPosition::new(x, y), LogicalSize::new(width, height));
}
