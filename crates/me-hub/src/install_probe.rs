use me_project::{EngineInfo, ProjectError, Result};
use std::{io::{self, Read}, path::Path, process::{ChildStdout, Command, Stdio}, sync::atomic::{AtomicBool, Ordering}, thread, time::{Duration, Instant}};

const MAX_REPORT_BYTES: usize = 16 * 1024;

pub(super) fn verify(command: &mut Command, executable: &Path, expected: &EngineInfo, cancel: &AtomicBool, timeout: Duration) -> Result<()> {
    let unavailable = |error: io::Error| ProjectError::at("EngineUnavailable", executable, error);
    let cancelled = || ProjectError::at("Cancelled", executable, "--engine-info cancelled");
    if cancel.load(Ordering::Acquire) { return Err(cancelled()); }
    super::hide_console(command);
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(unavailable)?;
    let mut output = Output::new(child.stdout.take().expect("piped role report"));
    let deadline = Instant::now() + timeout;
    let result = (|| loop {
        if cancel.load(Ordering::Acquire) { return Err(cancelled()); }
        let status = child.try_wait().map_err(unavailable)?;
        let bytes = output.poll(status.is_some()).map_err(|err| {
            if err.kind() == io::ErrorKind::InvalidData { ProjectError::at("EngineIdentityMismatch", executable, err) }
            else { unavailable(err) }
        })?;
        if let (Some(status), Some(bytes)) = (status, bytes) {
            let info: Option<EngineInfo> = std::str::from_utf8(bytes).ok().and_then(|text| ron::from_str(text).ok());
            if status.success() && info.as_ref() == Some(expected) { return Ok(()); }
            return Err(ProjectError::at("EngineIdentityMismatch", executable, format!("expected {expected:?}, reported {info:?} ({status})")));
        }
        if Instant::now() >= deadline {
            return Err(ProjectError::at("EngineUnavailable", executable, "--engine-info timed out"));
        }
        thread::sleep(Duration::from_millis(10));
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn oversized() -> io::Error { io::Error::new(io::ErrorKind::InvalidData, "--engine-info report exceeds 16 KiB") }

#[cfg(windows)]
struct Output {
    stdout: ChildStdout,
    bytes: Vec<u8>,
}

#[cfg(windows)]
impl Output {
    fn new(stdout: ChildStdout) -> Self { Self { stdout, bytes: Vec::new() } }

    fn poll(&mut self, exited: bool) -> io::Result<Option<&[u8]>> {
        use std::{os::windows::io::AsRawHandle, ptr::null_mut};
        use windows_sys::Win32::{Foundation::ERROR_BROKEN_PIPE, System::Pipes::PeekNamedPipe};
        loop {
            let mut available = 0;
            // Windows anonymous stdout pipes support peeking without blocking on a child.
            let ready = unsafe { PeekNamedPipe(self.stdout.as_raw_handle(), null_mut(), 0, null_mut(), &mut available, null_mut()) };
            if ready == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) { return Ok(Some(&self.bytes)); }
                return Err(error);
            }
            if available == 0 { return Ok(exited.then_some(&self.bytes)); }
            if available as usize > MAX_REPORT_BYTES - self.bytes.len() { return Err(oversized()); }
            let mut buffer = [0; 4096];
            let limit = buffer.len().min(available as usize);
            let count = self.stdout.read(&mut buffer[..limit])?;
            if count == 0 { return Ok(Some(&self.bytes)); }
            self.bytes.extend_from_slice(&buffer[..count]);
        }
    }
}

#[cfg(not(windows))]
struct Output {
    receive: std::sync::mpsc::Receiver<io::Result<Vec<u8>>>,
    bytes: Option<Vec<u8>>,
}

#[cfg(not(windows))]
impl Output {
    fn new(stdout: ChildStdout) -> Self {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout.take(MAX_REPORT_BYTES as u64 + 1).read_to_end(&mut bytes).map(|_| bytes);
            let _ = send.send(result);
        });
        Self { receive, bytes: None }
    }

    fn poll(&mut self, _: bool) -> io::Result<Option<&[u8]>> {
        if self.bytes.is_none() && let Ok(result) = self.receive.try_recv() {
            let bytes = result?;
            if bytes.len() > MAX_REPORT_BYTES { return Err(oversized()); }
            self.bytes = Some(bytes);
        }
        Ok(self.bytes.as_deref())
    }
}

#[cfg(test)]
#[path = "install_probe_tests.rs"]
mod tests;
