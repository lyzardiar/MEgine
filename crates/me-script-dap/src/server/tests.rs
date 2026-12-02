use super::*;
use std::io::{BufRead, BufReader};
use std::sync::Mutex;

const WAIT: Duration = Duration::from_secs(3);
static READ_PROBE: Mutex<Option<(SocketAddr, Sender<(usize, Instant)>)>> = Mutex::new(None);

pub(super) fn record_socket_read(stream: &TcpStream, bytes: usize, at: Instant) {
    if let Some((address, probe)) = &*READ_PROBE.lock().unwrap() && stream.local_addr().ok() == Some(*address) {
        let _ = probe.send((bytes, at));
    }
}

fn request(seq: u64, command: &str) -> Vec<u8> {
    protocol::encode(&json!({ "type": "request", "seq": seq, "command": command })).unwrap()
}

fn response(client: &mut BufReader<TcpStream>, seq: u64) {
    loop {
        let mut line = String::new();
        client.read_line(&mut line).unwrap();
        let len = line.strip_prefix("Content-Length: ").unwrap().trim().parse().unwrap();
        line.clear();
        client.read_line(&mut line).unwrap();
        assert_eq!(line, "\r\n");
        let mut bytes = vec![0; len];
        client.read_exact(&mut bytes).unwrap();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        if value["type"] == "event" { continue; }
        assert_eq!(value["request_seq"], seq);
        assert_eq!(value["success"], true);
        break;
    }
}

#[test]
fn loopback_request_write_to_server_read() {
    let (mut server, _engine) = DapServer::start(0).unwrap();
    let stream = TcpStream::connect(server.local_addr()).unwrap();
    stream.set_nodelay(true).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_write_timeout(Some(WAIT)).unwrap();
    let mut client = BufReader::new(stream);
    for (seq, command) in [(1, "initialize"), (2, "attach"), (3, "configurationDone")] {
        client.get_mut().write_all(&request(seq, command)).unwrap();
        response(&mut client, seq);
    }
    let (tx, rx) = mpsc::channel();
    *READ_PROBE.lock().unwrap() = Some((server.local_addr(), tx));
    let mut micros = Vec::new();
    for seq in 4..=44 {
        thread::sleep(Duration::from_millis(18 + (seq * 7) % 16));
        let request = request(seq, "threads");
        client.get_mut().write_all(&request).unwrap();
        let written = Instant::now();
        let mut remaining = request.len();
        let last_read = loop {
            let (count, at) = rx.recv_timeout(WAIT).unwrap();
            remaining -= count;
            if remaining == 0 { break at; }
        };
        response(&mut client, seq);
        let latency = |end: Instant, start: Instant| {
            if end >= start { (end - start).as_secs_f64() * 1e6 } else { -(start - end).as_secs_f64() * 1e6 }
        };
        if seq > 4 { micros.push(latency(last_read, written)); }
    }
    server.stop();
    *READ_PROBE.lock().unwrap() = None;
    micros.sort_by(f64::total_cmp);
    println!("DAP TCP write-completed to last server read us, n={}, min={:.1}, p50={:.1}, p95={:.1}, max={:.1}",
        micros.len(), micros[0], (micros[19] + micros[20]) / 2.0, micros[37], micros[39]);
}
