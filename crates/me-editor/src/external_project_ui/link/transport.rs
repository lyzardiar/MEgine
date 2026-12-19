use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_DESCRIPTOR: u64 = 256 * 1024;

#[derive(Deserialize)]
struct Descriptor {
    protocol: u32,
    root: PathBuf,
    pid: u32,
    version: String,
    port: u16,
    token: String,
}

fn normalized_root(root: &Path) -> Result<String, String> {
    let path = root
        .canonicalize()
        .map_err(|_| "Creator project directory is unavailable.")?;
    if !path.is_dir() {
        return Err("Creator project root must be a directory.".into());
    }
    let path = path
        .to_str()
        .ok_or("Creator project path is not valid Unicode.")?;
    #[cfg(windows)]
    let path = {
        let plain = if let Some(remote) = path.strip_prefix(r"\\?\UNC\") {
            format!("//{remote}")
        } else {
            path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
        };
        plain.replace('\\', "/").to_lowercase()
    };
    Ok(path.trim_end_matches('/').to_owned())
}

pub(super) fn descriptor_path(root: &Path) -> Result<PathBuf, String> {
    let key = Sha256::digest(normalized_root(root)?.as_bytes());
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var_os(home_var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("Could not locate the user profile for Creator Link.")?;
    Ok(home
        .join(".mengine")
        .join("creator-link")
        .join(format!("{key:x}.json")))
}

fn read_descriptor(root: &Path, path: &Path) -> Result<Descriptor, String> {
    let metadata = fs::symlink_metadata(path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => "Creator Link is offline. Open this project in Creator 3.8.5 and enable its MEngine Link extension.",
        _ => "Could not inspect the Creator Link descriptor.",
    })?;
    if !metadata.is_file() || metadata.len() > MAX_DESCRIPTOR {
        return Err("Invalid Creator Link descriptor file.".into());
    }
    let file = File::open(path).map_err(|_| "Could not open Creator Link descriptor.")?;
    let mut bytes = Vec::new();
    file.take(MAX_DESCRIPTOR + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read Creator Link descriptor.")?;
    if bytes.len() as u64 > MAX_DESCRIPTOR {
        return Err("Creator Link descriptor exceeds the size limit.".into());
    }
    // Do not propagate serde diagnostics: they can quote values from the descriptor.
    let desc: Descriptor =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Creator Link descriptor.")?;
    if desc.protocol != 1 || desc.version != "3.8.5" {
        return Err("Creator Link requires Creator 3.8.5 and protocol version 1.".into());
    }
    if desc.pid == 0
        || desc.port == 0
        || desc.token.len() != 64
        || !desc.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid Creator Link endpoint or credentials.".into());
    }
    if !desc.root.is_absolute() || normalized_root(&desc.root)? != normalized_root(root)? {
        return Err("Creator Link descriptor belongs to a different project.".into());
    }
    Ok(desc)
}

pub(super) fn request(root: &Path, method: &str, params: Value) -> Result<Value, String> {
    let endpoint = read_descriptor(root, &descriptor_path(root)?)?;
    exchange(&endpoint, method, params)
}

fn exchange(endpoint: &Descriptor, method: &str, params: Value) -> Result<Value, String> {
    let mut body = serde_json::to_vec(&json!({
        "protocol": 1, "method": method, "params": params, "token": endpoint.token
    }))
    .map_err(|_| "Invalid Creator Link request.")?;
    body.push(b'\n');
    if body.len() > MAX_FRAME {
        return Err("Creator Link request exceeds 2 MiB.".into());
    }
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, endpoint.port);
    let mut stream = TcpStream::connect_timeout(&address.into(), Duration::from_secs(1))
        .map_err(|_| "Creator Link is offline or its session has expired. Reopen the project or reload the extension in Creator.")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "Could not set Creator Link write timeout.")?;
    stream
        .write_all(&body)
        .map_err(|_| "Creator Link connection failed while sending the request.")?;
    let timeout = if matches!(method, "status" | "stop") {
        3
    } else {
        60
    };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut line = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("Creator Link timed out. The operation's outcome is unknown.".into());
        }
        stream
            .set_read_timeout(Some(left))
            .map_err(|_| "Could not set Creator Link read timeout.")?;
        let n = stream.read(&mut chunk).map_err(
            |_| "Creator Link response unavailable. The operation's outcome is unknown.",
        )?;
        if n == 0 {
            return Err("Creator Link disconnected before completing the response.".into());
        }
        let newline = chunk[..n].iter().position(|&b| b == b'\n');
        let len = newline.unwrap_or(n);
        if line.len() + len >= MAX_FRAME {
            return Err("Creator Link response exceeds 2 MiB.".into());
        }
        line.extend_from_slice(&chunk[..len]);
        if newline.is_some() {
            break;
        }
    }
    let mut reply: Value =
        serde_json::from_slice(&line).map_err(|_| "Invalid Creator Link response JSON.")?;
    match reply.get("ok").and_then(Value::as_bool) {
        Some(true) => reply
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| "Missing Creator Link result.".into()),
        Some(false) => {
            let message = reply
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Creator rejected the request.");
            Err(message
                .replace(endpoint.token.as_str(), "[redacted]")
                .chars()
                .take(1024)
                .collect())
        }
        None => Err("Invalid Creator Link response envelope.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Project(PathBuf);

    impl Project {
        fn new() -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            loop {
                let name = format!(
                    "MEngine-Creator-雪-{}-{}",
                    std::process::id(),
                    SEQUENCE.fetch_add(1, Ordering::Relaxed)
                );
                let path = std::env::temp_dir().join(name);
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("create test project: {err}"),
                }
            }
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn descriptor_matches_project_and_validates_credentials() {
        let project = Project::new();
        let other = Project::new();
        let file = project.0.join("descriptor.json");
        let mut record = json!({
            "root": project.0, "protocol": 1, "version": "3.8.5",
            "token": "fa".repeat(32), "pid": 123, "port": 12345
        });
        fs::write(&file, record.to_string()).unwrap();
        assert_eq!(
            read_descriptor(&project.0.join("."), &file).unwrap().port,
            12345
        );
        assert!(read_descriptor(&other.0, &file).is_err());
        for (field, value) in [
            ("token", json!("z".repeat(64))),
            ("version", json!("3.8.6")),
            ("port", json!(0)),
            ("protocol", json!(2)),
            ("pid", json!(0)),
        ] {
            let old = record[field].take();
            record[field] = value;
            fs::write(&file, record.to_string()).unwrap();
            assert!(read_descriptor(&project.0, &file).is_err());
            record[field] = old;
        }
        fs::write(&file, vec![b' '; (MAX_DESCRIPTOR + 1) as usize]).unwrap();
        assert!(read_descriptor(&project.0, &file).is_err());
        assert!(read_descriptor(&project.0, &other.0).is_err());
    }

    fn round_trip(reply: Vec<u8>) -> Result<Value, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let message: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(
                message,
                json!({"protocol": 1, "method": "status", "params": {"scene": "雪"}, "token": "ab".repeat(32)})
            );
            // The client can close the stream early for an oversized response.
            let _ = stream.write_all(&reply);
        });
        let endpoint = Descriptor {
            protocol: 1,
            version: "3.8.5".into(),
            root: PathBuf::new(),
            pid: 123,
            port,
            token: "ab".repeat(32),
        };
        let result = exchange(&endpoint, "status", json!({"scene": "雪"}));
        peer.join().unwrap();
        result
    }

    #[test]
    fn reads_one_json_line_and_redacts_remote_errors() {
        assert_eq!(
            round_trip(b"{\"ok\":true,\"result\":null}\n".to_vec()).unwrap(),
            Value::Null
        );
        let error_reply = format!(
            "{{\"ok\":false,\"error\":\"denied {}\"}}\n",
            "ab".repeat(32)
        );
        assert_eq!(
            round_trip(error_reply.into_bytes()).unwrap_err(),
            "denied [redacted]"
        );
    }

    #[test]
    fn rejects_incomplete_or_oversized_replies() {
        assert!(round_trip(b"{\"ok\":true,\"result\":1}".to_vec()).is_err());
        assert!(round_trip(b"{\"ok\":true}\n".to_vec()).is_err());
        assert!(round_trip(vec![b' '; MAX_FRAME]).is_err());
    }
}
