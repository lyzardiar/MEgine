//! Unicode system clipboard for the Windows desktop hosts.

#[cfg(all(windows, feature = "winit"))]
mod windows {
    use std::ffi::c_void;
    use std::ptr::copy_nonoverlapping;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    type Handle = *mut c_void;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 2;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(owner: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn SetClipboardData(format: u32, data: Handle) -> Handle;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
        fn GlobalFree(memory: Handle) -> Handle;
        fn GlobalLock(memory: Handle) -> Handle;
        fn GlobalUnlock(memory: Handle) -> i32;
        fn GlobalSize(memory: Handle) -> usize;
    }

    struct OpenClipboardGuard;

    impl OpenClipboardGuard {
        fn new(window: &Window) -> Option<Self> {
            let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None; };
            // Winit keeps the live HWND valid during this call.
            if unsafe { OpenClipboard(handle.hwnd.get() as Handle) } == 0 { return None; }
            Some(Self)
        }
    }

    impl Drop for OpenClipboardGuard {
        fn drop(&mut self) {
            // Each guard owns one successful OpenClipboard on this thread.
            unsafe { CloseClipboard(); }
        }
    }

    pub fn read(window: &Window) -> Option<String> {
        let _clipboard = OpenClipboardGuard::new(window)?;
        // The clipboard owns this memory. Keep it open and lock the handle while reading.
        unsafe {
            let memory = GetClipboardData(CF_UNICODETEXT);
            if memory.is_null() { return None; }
            let count = (GlobalSize(memory) / size_of::<u16>()).min(16384);
            let data = GlobalLock(memory).cast::<u16>();
            if data.is_null() { return None; }
            let text = std::slice::from_raw_parts(data, count);
            let end = text.iter().position(|&unit| unit == 0).unwrap_or(count);
            let text = String::from_utf16_lossy(&text[..end]);
            GlobalUnlock(memory);
            Some(text)
        }
    }

    pub fn write(window: &Window, text: &str) {
        let Some(_clipboard) = OpenClipboardGuard::new(window) else { return; };
        let units: Vec<u16> = text.encode_utf16().take_while(|&unit| unit != 0).chain(std::iter::once(0)).collect();
        // Allocate a movable, terminated UTF-16 buffer. Ownership transfers on a successful set.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(units.as_slice()));
            if memory.is_null() { return; }
            let data = GlobalLock(memory).cast::<u16>();
            if !data.is_null() {
                copy_nonoverlapping(units.as_ptr(), data, units.len());
                GlobalUnlock(memory);
                if EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, memory).is_null() { return; }
            }
            GlobalFree(memory);
        }
    }
}

#[cfg(all(windows, feature = "winit"))]
pub use windows::{read, write};

#[cfg(all(not(windows), feature = "winit"))]
pub fn read(_: &winit::window::Window) -> Option<String> { None }

#[cfg(all(not(windows), feature = "winit"))]
pub fn write(_: &winit::window::Window, _: &str) {}
