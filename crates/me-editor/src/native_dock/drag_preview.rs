//! The desktop drag ghost uses Win32 composition and only uploads a new bitmap when its appearance changes.

use crate::dock_host::{DOCK_GHOST_OFFSET, DOCK_GHOST_PADDING, dock_ghost_label, dock_ghost_style};
use me_ui::UiStyle;
use std::{mem::size_of, ptr::{null, null_mut}};
use windows_sys::{
    Win32::{Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, POINT, RECT, SIZE}, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    w,
};
use winit::{platform::windows::MonitorHandleExtWindows, raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::Window};

pub(super) struct Preview {
    hwnd: HWND,
    monitor: Option<Monitor>,
    image: Option<Image>,
    position: Option<[i32; 2]>,
}

#[derive(Clone, Copy)]
struct Monitor { handle: HMONITOR, bounds: RECT, scale: f32 }

struct Image { title: String, scale: f32, max_width: i32, width: i32, height: i32 }

unsafe extern "system" fn preview_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl Preview {
    pub(super) fn new(main: &Window) -> Option<Self> {
        let RawWindowHandle::Win32(raw) = main.window_handle().ok()?.as_raw() else { return None; };
        let owner = raw.hwnd.get() as HWND;
        let class_name = w!("MEngineDockDragPreview");
        // This owned popup has no input, taskbar entry, swapchain or accessibility host.
        let hwnd = unsafe {
            let instance = GetWindowLongPtrW(owner, GWLP_HINSTANCE) as _;
            let class = WNDCLASSW { lpfnWndProc: Some(preview_proc), hInstance: instance, lpszClassName: class_name, ..Default::default() };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS { return None; }
            CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                class_name, null(), WS_POPUP | WS_DISABLED, 0, 0, 0, 0, owner, null_mut(), instance, null())
        };
        (!hwnd.is_null()).then_some(Self { hwnd, monitor: None, image: None, position: None })
    }

    fn monitor(&mut self, main: &Window, cursor: [i32; 2]) -> Option<Monitor> {
        let handle = unsafe { MonitorFromPoint(point(cursor), MONITOR_DEFAULTTONEAREST) };
        if let Some(monitor) = self.monitor.filter(|monitor| monitor.handle == handle) { return Some(monitor); }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(handle, &mut info) } == 0 { return None; }
        let scale = main.available_monitors().find(|m| m.hmonitor() == handle as isize)
            .map_or_else(|| main.scale_factor(), |m| m.scale_factor()) as f32;
        let monitor = Monitor { handle, bounds: info.rcMonitor, scale: scale.clamp(0.5, 4.0) };
        self.monitor = Some(monitor);
        Some(monitor)
    }

    pub(super) fn show(&mut self, main: &Window, cursor: [f32; 2], title: &str) -> bool {
        if self.present(main, cursor, title).is_some() { return true; }
        self.hide();
        false
    }

    fn present(&mut self, main: &Window, cursor: [f32; 2], title: &str) -> Option<()> {
        let cursor = cursor.map(|p| p.round() as i32);
        let Monitor { bounds, scale, .. } = self.monitor(main, cursor)?;
        let max_width = (bounds.right - bounds.left).max(1);
        if self.image.as_ref().is_none_or(|image| image.title != title || image.scale != scale || image.max_width != max_width) {
            let label = dock_ghost_label(title, true);
            let style = dock_ghost_style(&label);
            let width = pixels(style.width?, scale).clamp(1, max_width);
            let height = pixels(style.height?, scale);
            if !paint(self.hwnd, &label, &style, scale, width, height) { return None; }
            self.image = Some(Image { title: title.to_owned(), scale, max_width, width, height });
        }
        let image = self.image.as_ref()?;
        let [dx, dy] = DOCK_GHOST_OFFSET.map(|offset| pixels(offset, scale));
        let position = [near_pointer(cursor[0], dx, image.width, bounds.left, bounds.right),
            near_pointer(cursor[1], dy, image.height, bounds.top, bounds.bottom)];
        if self.position != Some(position) {
            let order = if self.position.is_none() { SWP_SHOWWINDOW } else { SWP_NOZORDER };
            if unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, position[0], position[1], 0, 0, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSIZE | order) } == 0 { return None; }
            self.position = Some(position);
        }
        Some(())
    }

    pub(super) fn hide(&mut self) {
        if self.position.take().is_some() {
            unsafe { SetWindowPos(self.hwnd, null_mut(), 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER); }
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) { unsafe { DestroyWindow(self.hwnd); } }
}

fn pixels(value: f32, scale: f32) -> i32 { (value * scale).round() as i32 }

fn point([x, y]: [i32; 2]) -> POINT { POINT { x, y } }

fn near_pointer(cursor: i32, gap: i32, length: i32, min: i32, max: i32) -> i32 {
    let after = cursor + gap;
    let candidate = if after + length <= max { after } else { cursor - gap - length };
    candidate.clamp(min, (max - length).max(min))
}

fn paint(hwnd: HWND, label: &str, style: &UiStyle, scale: f32, width: i32, height: i32) -> bool {
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32,
        biCompression: BI_RGB, ..Default::default()
    }, ..Default::default() };
    let text: Vec<_> = label.encode_utf16().collect();
    let padding = pixels(DOCK_GHOST_PADDING, scale).min(width / 4);
    let mut text_rect = RECT { left: padding, top: 0, right: width - padding, bottom: height };
    // The memory DC and its selected bitmap stay local to this upload. Flush GDI before reading or writing DIB bits.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() { return false; }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() { DeleteObject(bitmap); }
            DeleteDC(dc);
            return false;
        }
        let old_bitmap = SelectObject(dc, bitmap);
        if old_bitmap.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return false;
        }
        let count = width as usize * height as usize;
        std::slice::from_raw_parts_mut(bits.cast::<u32>(), count).fill(0);
        let font = CreateFontW(-pixels(style.font_size, scale), 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0,
            DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, DEFAULT_PITCH as u32, w!("Segoe UI"));
        let old_font = if font.is_null() { null_mut() } else { SelectObject(dc, font) };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ff_ffff);
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut text_rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        GdiFlush();
        if !old_font.is_null() { SelectObject(dc, old_font); }
        if !font.is_null() { DeleteObject(font); }
        composite_pixels(std::slice::from_raw_parts_mut(bits.cast::<u32>(), count), width, height, scale, style);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 240, AlphaFormat: AC_SRC_ALPHA as u8 };
        let updated = UpdateLayeredWindow(hwnd, null_mut(), null(), &SIZE { cx: width, cy: height }, dc, &point([0, 0]), 0, &blend, ULW_ALPHA) != 0;
        SelectObject(dc, old_bitmap);
        DeleteObject(bitmap);
        DeleteDC(dc);
        updated
    }
}

fn composite_pixels(buffer: &mut [u32], width: i32, height: i32, scale: f32, style: &UiStyle) {
    let radius = (style.corner_radius * scale).min(width.min(height) as f32 * 0.5);
    let border = style.border_width * scale;
    for (row, pixels) in buffer.chunks_exact_mut(width as usize).enumerate() {
        for (column, value) in pixels.iter_mut().enumerate() {
            let x = column as f32 + 0.5;
            let y = row as f32 + 0.5;
            let dx = x - x.clamp(radius, width as f32 - radius);
            let dy = y - y.clamp(radius, height as f32 - radius);
            let distance = dx.hypot(dy);
            let alpha = (radius + 0.5 - distance).clamp(0.0, 1.0);
            let fill = (radius - border + 0.5 - distance).clamp(0.0, 1.0);
            let ink = (*value & 0xff) as f32 / 255.0;
            let [r, g, b] = [0, 1, 2].map(|i| {
                let text = style.fill_color[i] + (style.text_color[i] - style.fill_color[i]) * ink;
                ((text * fill + style.border_color[i] * (alpha - fill)) * 255.0).round() as u8
            });
            *value = u32::from_le_bytes([b, g, r, (alpha * 255.0).round() as u8]);
        }
    }
}

#[test]
fn desktop_ghost_uses_signed_monitor_coordinates_and_flips_at_edges() {
    assert_eq!(near_pointer(-1350, pixels(10.0, 1.5), 300, -1920, 0), -1335);
    assert_eq!(near_pointer(-10, pixels(10.0, 1.5), 300, -1920, 0), -325);
    assert_eq!(near_pointer(-4, pixels(8.0, 2.0), 52, -1080, 0), -72);
    assert_eq!(near_pointer(-1919, 15, 1920, -1920, 0), -1920);
}

#[test]
fn desktop_ghost_hides_only_the_client_pill() {
    use crate::{dock_host::attach_dock_drag_overlay, state::{DockDragPreview, EditorState}};
    use me_ui::{DockDropZone, UiRect, UiTree, WidgetKind};

    let mut state = EditorState::default();
    state.dock_drag = Some(DockDragPreview {
        src_path: "r".into(), src_idx: 0, label: "Inspector".into(), cursor: [-5.0, 50.0],
        target: Some(("r".into(), UiRect { width: 120.0, height: 200.0, ..Default::default() }, DockDropZone::Center)),
        float_drop: false,
    });
    for desktop in [true, false] {
        state.native_docks.desktop_drag_preview = desktop;
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
        attach_dock_drag_overlay(&mut tree, root, &state);
        assert_eq!(tree.iter().any(|(_, node)| node.name == "DockDragGhost::pill"), !desktop);
        assert!(tree.iter().any(|(_, node)| node.name == "DockDropPreviewBox::bg"));
    }
}
