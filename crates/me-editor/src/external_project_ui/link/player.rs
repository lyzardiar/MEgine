//! Own only the game window started by this link. An Edge launch can hand off
//! to a child process, so the initial process handle alone isn't sufficient.
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Default)]
pub(super) struct Player {
    #[cfg(windows)]
    live: std::sync::Arc<parking_lot::Mutex<Option<windows::Target>>>,
}

impl Player {
    pub(super) fn running(&self) -> bool {
        #[cfg(windows)]
        if let Some(slot) = self.live.try_lock() {
            return slot.as_ref().is_some_and(windows::Target::open);
        }
        false
    }

    // A manual close needs one notification too. A retired window stays in
    // the slot only to guard profile reuse and cannot trigger a second Stop.
    pub(super) fn closed_by_user(&self) -> bool {
        #[cfg(windows)]
        if let Some(slot) = self.live.try_lock() {
            return slot.as_ref().is_some_and(windows::Target::closed_by_user);
        }
        false
    }

    pub(super) fn play(
        &self,
        url: &str,
        project: &Path,
        size: [u32; 2],
        cancelled: &AtomicBool,
    ) -> Result<(), String> {
        let mut command = super::launch::local_game_command(url, project, size)?;
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled.".into());
        }
        #[cfg(windows)]
        {
            // Keep the existing game if validation of the new scene fails.
            let mut slot = self.live.lock();
            if let Some(old) = slot.as_mut() {
                old.close_window()?;
                old.wait_for_profile()?;
                *slot = None;
            }
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled.".into());
            }
            *slot = Some(windows::Target::launch(&mut command, cancelled)?);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = &mut command;
            Err("The local Edge game player requires Windows.".into())
        }
    }

    pub(super) fn stop(&self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let mut slot = self.live.lock();
            if let Some(target) = slot.as_mut() {
                // The game is stopped when the owned window is gone. Keep the
                // process handle for profile handoff on the next Play.
                target.close_window()?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::WindowsAndMessaging::*,
    };

    pub(super) struct Target {
        window: usize,
        pid: u32,
        process: OwnedHandle,
    }

    // A new, unrelated Edge window must never qualify by title or class.
    fn candidates(launcher: u32) -> Vec<u32> {
        let mut pids = vec![launcher];
        // SAFETY: this process owns the snapshot and the buffer; no borrowed
        // pointer survives a synchronous call to the Toolhelp API.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return pids;
            }
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                if entry.th32ParentProcessID == launcher {
                    pids.push(entry.th32ProcessID);
                }
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        pids
    }

    fn window_pid(window: HWND) -> u32 {
        let mut id = 0;
        // SAFETY: the output lives for the call. Invalid handles return zero.
        unsafe {
            GetWindowThreadProcessId(window, &mut id);
        }
        id
    }

    fn widget(window: HWND) -> bool {
        let mut text = [0u16; 64];
        // SAFETY: the writable slice includes space for the terminator.
        let len = unsafe { GetClassNameW(window, text.as_mut_ptr(), text.len() as i32) };
        len > 0
            && text[..len as usize]
                .iter()
                .copied()
                .eq("Chrome_WidgetWin_1".encode_utf16())
    }

    struct Search {
        pids: Vec<u32>,
        windows: Vec<(usize, u32)>,
    }
    unsafe extern "system" fn find(window: HWND, param: LPARAM) -> i32 {
        // SAFETY: EnumWindows invokes this synchronously with the pointer to
        // our stack-local Search. No other code accesses it during the call.
        let search = unsafe { &mut *(param as *mut Search) };
        let pid = window_pid(window);
        if !search.pids.contains(&pid) || !widget(window) || unsafe { IsWindowVisible(window) } == 0
        {
            return 1;
        }
        let mut title = [0u16; 192];
        let len = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
        if len > 0 && String::from_utf16_lossy(&title[..len as usize]).starts_with("Cocos Creator")
        {
            search.windows.push((window as usize, pid));
        }
        1
    }

    fn image_handle(pid: u32, expected: &Path) -> Option<OwnedHandle> {
        // SAFETY: convert the newly opened handle exactly once. No terminate
        // rights are requested. Retain the handle to distinguish recycled PIDs.
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if raw.is_null() {
            return None;
        }
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut path = vec![0u16; 32768];
        let mut size = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut size) } == 0 {
            return None;
        }
        let actual = std::ffi::OsString::from_wide(&path[..size as usize]);
        (std::fs::canonicalize(actual).ok()? == expected).then_some(process)
    }

    impl Target {
        pub(super) fn launch(
            command: &mut Command,
            cancelled: &AtomicBool,
        ) -> Result<Self, String> {
            let image = std::fs::canonicalize(command.get_program()).map_err(|e| e.to_string())?;
            let child = command
                .spawn()
                .map_err(|e| format!("Could not start the local Edge player: {e}"))?;
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                let mut search = Search {
                    pids: candidates(child.id()),
                    windows: Vec::new(),
                };
                // SAFETY: the stack-local search remains exclusive until EnumWindows returns.
                unsafe {
                    EnumWindows(Some(find), (&mut search as *mut Search) as LPARAM);
                }
                if let [(window, pid)] = search.windows.as_slice()
                    && let Some(process) = image_handle(*pid, &image)
                {
                    let target = Self {
                        window: *window,
                        pid: *pid,
                        process,
                    };
                    if target.open() {
                        if cancelled.load(Ordering::Acquire) {
                            return Err("Cancelled.".into());
                        }
                        return Ok(target);
                    }
                }
                if Instant::now() >= deadline {
                    return Err("Could not identify a unique game window. Close it manually before retrying.".into());
                }
                std::thread::sleep(Duration::from_millis(140));
            }
        }

        pub(super) fn open(&self) -> bool {
            if self.window == 0 {
                return false;
            }
            let hwnd = self.window as HWND;
            // SAFETY: the process handle is live for at least this call.
            (unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_TIMEOUT })
                && window_pid(hwnd) == self.pid
                && widget(hwnd)
        }

        pub(super) fn closed_by_user(&self) -> bool {
            self.window != 0 && !self.open()
        }

        fn request_close(&self) -> bool {
            if !self.open() {
                return true;
            }
            // SAFETY: request ordinary window close, without terminating a process.
            unsafe { PostMessageW(self.window as HWND, WM_CLOSE, 0, 0) != 0 }
        }

        pub(super) fn close_window(&mut self) -> Result<(), String> {
            if !self.request_close() && self.open() {
                return Err(
                    "Edge declined the close request. Close the game window manually.".into(),
                );
            }
            let deadline = Instant::now() + Duration::from_secs(6);
            while self.open() {
                if Instant::now() >= deadline {
                    return Err("Game is still open. Check Edge before trying again.".into());
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            // Never send another close request to a potentially recycled HWND.
            self.window = 0;
            Ok(())
        }

        pub(super) fn wait_for_profile(&self) -> Result<(), String> {
            // Chromium releases the per-project profile after its window has
            // closed. This wait belongs to the next launch, not the Stop RPC.
            // SAFETY: the OwnedHandle stays live through the wait.
            if unsafe { WaitForSingleObject(self.process.as_raw_handle(), 12_000) } != WAIT_OBJECT_0
            {
                return Err(
                    "The game player is still closing. Check Edge before running again.".into(),
                );
            }
            Ok(())
        }
    }

    #[cfg(test)]
    #[test]
    fn closing_an_absent_window_never_waits_for_the_process() {
        // Use an actual live process that will not exit during this test.
        // SAFETY: Opening our own process grants only synchronization rights.
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, std::process::id()) };
        assert!(!raw.is_null());
        let mut target = Target {
            // An invalid, previously assigned window handle.
            window: usize::MAX,
            pid: std::process::id(),
            // SAFETY: this non-null OpenProcess result is owned exactly once.
            process: unsafe { OwnedHandle::from_raw_handle(raw) },
        };
        assert!(target.closed_by_user());
        target.close_window().unwrap();
        assert!(!target.open());
        assert!(!target.closed_by_user());
        assert_eq!(unsafe { WaitForSingleObject(raw, 0) }, WAIT_TIMEOUT);
    }

    impl Drop for Target {
        fn drop(&mut self) {
            self.request_close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_player_does_not_consume_or_stop_other_browser_windows() {
        let player = Player::default();
        assert!(!player.running());
        player.clone().stop().unwrap();
        assert!(!player.running());
    }
}
