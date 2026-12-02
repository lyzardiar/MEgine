use std::{ffi::CString, io};

pub fn install() {
    let _ = tracing_subscriber::fmt().with_ansi(false).without_time()
        .with_max_level(tracing::Level::INFO).with_writer(|| LogWriter(Vec::new())).try_init();
    std::panic::set_hook(Box::new(|panic| line(&panic.to_string(), true)));
}

pub fn json(label: &str, data: &impl serde::Serialize, error: bool) {
    match serde_json::to_string(data) {
        Ok(data) => line(&format!("{label} {data}"), error),
        Err(cause) => line(&format!("{label} serialization failed: {cause}"), true),
    }
}

fn line(message: &str, error: bool) {
    let bounded: String = message.chars().map(|c| if c == '\0' { '�' } else { c }).collect();
    if let Ok(text) = CString::new(bounded) {
        let priority = if error { ndk_sys::android_LogPriority::ANDROID_LOG_ERROR } else { ndk_sys::android_LogPriority::ANDROID_LOG_INFO };
        unsafe { ndk_sys::__android_log_write(priority.0 as i32, c"MEnginePlayer".as_ptr(), text.as_ptr()); }
    }
}

struct LogWriter(Vec<u8>);

impl io::Write for LogWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> { self.0.extend_from_slice(bytes); Ok(bytes.len()) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

impl Drop for LogWriter {
    fn drop(&mut self) {
        for message in String::from_utf8_lossy(&self.0).lines() { line(message, message.starts_with("ERROR")); }
    }
}
