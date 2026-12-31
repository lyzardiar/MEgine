use super::{BufRead, BufReader, Record, Subscription, io, mpsc};
use std::process::{Child, Command, Stdio};

pub(super) struct Logcat(Child);

impl Drop for Logcat {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn command(serial: &str) -> io::Result<Command> {
    if serial.is_empty() || serial.starts_with('-') || !serial.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:[]".contains(&b)) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Expected adb://SERIAL from adb devices"));
    }
    let mut command = Command::new("adb");
    command.args(["-s", serial, "logcat", "-v", "epoch", "-T", "1", "MEnginePlayer:V", "*:S"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    Ok(command)
}

pub(super) fn subscribe(serial: &str) -> io::Result<Subscription> {
    let mut adb = Logcat(command(serial)?.spawn()?);
    let stdout = adb.0.stdout.take().expect("piped logcat output");
    let (send, events) = mpsc::sync_channel(256);
    std::thread::Builder::new().name("player-logcat".into()).spawn(move || {
        if send.send(Ok(Vec::new())).is_err() { return; }
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(record) = parse(&line) && send.send(Ok(vec![record])).is_err() { break; }
        }
    })?;
    Ok(Subscription { _guard: None, adb: Some(adb), events })
}

fn parse(line: &str) -> Option<Record> {
    let (header, message) = line.split_once(" MEnginePlayer: ")?;
    let mut parts = header.split_whitespace();
    let time = parts.next()?.to_owned();
    let priority = parts.next_back()?;
    let message = message.trim_start();
    let (level, message) = message.split_once(' ').filter(|(s, _)| matches!(*s, "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE"))
        .unwrap_or((priority, message));
    let level = match level { "ERROR" | "E" | "F" => "ERR", "WARN" | "W" => "WARN", _ => "INFO" };
    let (target, message) = message.split_once(": ").unwrap_or(("MEnginePlayer", message));
    Some(Record { time, level, target: target.into(), message: message.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_requires_an_explicit_device_and_filters_the_player_tag() {
        for serial in ["", "-a", "device logcat", "x/y", "x;cmd"] { assert!(command(serial).is_err()); }
        let cmd = command("127.0.0.1:7555").unwrap();
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-s", "127.0.0.1:7555", "logcat", "-v", "epoch", "-T", "1", "MEnginePlayer:V", "*:S"]);
    }

    #[test]
    fn adb_keeps_tracing_severity_and_unstructured_player_messages() {
        assert!(parse("--------- beginning of main").is_none());
        assert!(parse("123.456 100 200 I Other: hello").is_none());
        let entry = parse("123.456 100 200 I MEnginePlayer:  WARN scene::load: 载入: 地图").unwrap();
        assert_eq!((entry.time.as_str(), entry.level, entry.target.as_str(), entry.message.as_str()), ("123.456", "WARN", "scene::load", "载入: 地图"));
        let entry = parse("124.456 100 200 E MEnginePlayer: panic").unwrap();
        assert_eq!((entry.level, entry.target.as_str(), entry.message.as_str()), ("ERR", "MEnginePlayer", "panic"));
    }
}
