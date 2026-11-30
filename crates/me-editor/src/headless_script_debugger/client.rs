use serde_json::{Value, json};
use std::{collections::VecDeque, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, TcpStream}, path::Path, time::Duration};

pub(super) const DEADLINE: Duration = Duration::from_secs(12);

pub(super) struct Client {
    stream: BufReader<TcpStream>,
    seq: u32,
    events: VecDeque<Value>,
}

impl Client {
    pub fn connect(port: u16) -> Self {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect to Editor DAP");
        stream.set_nodelay(true).unwrap();
        stream.set_read_timeout(Some(DEADLINE)).unwrap();
        stream.set_write_timeout(Some(DEADLINE)).unwrap();
        let mut client = Self { stream: BufReader::new(stream), seq: 0, events: VecDeque::new() };
        assert_eq!(client.request("initialize", json!({"adapterID": "mengine-js"}))["supportsHitConditionalBreakpoints"], true);
        client.request("attach", json!({}));
        client.event("initialized");
        client
    }

    pub fn request(&mut self, command: &str, arguments: Value) -> Value {
        let result = self.exchange(command, arguments);
        assert_eq!(result["success"], true, "DAP {command}: {result}");
        result["body"].clone()
    }

    pub fn rejected(&mut self, command: &str, arguments: Value) {
        let result = self.exchange(command, arguments);
        assert_eq!(result["success"], false, "DAP {command}: {result}");
    }

    pub fn event(&mut self, name: &str) -> Value {
        if let Some(index) = self.events.iter().position(|message| message["event"] == name) {
            return self.events.remove(index).unwrap()["body"].clone();
        }
        loop {
            let message = self.read();
            if message["event"] == name { return message["body"].clone(); }
            self.events.push_back(message);
        }
    }

    pub fn breakpoints(&mut self, path: &Path, lines: &[u32]) -> Value {
        self.request("setBreakpoints", json!({"source": {"path": path}, "lines": lines}))["breakpoints"].clone()
    }

    pub fn frames(&mut self) -> Value {
        self.request("stackTrace", json!({"threadId": 1}))["stackFrames"].clone()
    }

    pub fn scopes(&mut self, frame: &Value) -> Value {
        self.request("scopes", json!({"frameId": frame["id"]}))["scopes"].clone()
    }

    pub fn vars(&mut self, reference: &Value) -> Value {
        self.request("variables", json!({"variablesReference": reference}))["variables"].clone()
    }

    pub fn resume(&mut self, command: &str) { self.request(command, json!({"threadId": 1})); }

    fn exchange(&mut self, command: &str, arguments: Value) -> Value {
        self.seq += 1;
        let body = json!({"seq": self.seq, "type": "request", "command": command, "arguments": arguments}).to_string();
        let writer = self.stream.get_mut();
        write!(writer, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write DAP request");
        loop {
            let message = self.read();
            if message["request_seq"] == self.seq { return message; }
            assert_eq!(message["type"], "event", "unexpected DAP response");
            self.events.push_back(message);
        }
    }

    fn read(&mut self) -> Value {
        let mut header = String::new();
        self.stream.read_line(&mut header).expect("read DAP header");
        let length: usize = header.trim().strip_prefix("Content-Length: ").expect("DAP Content-Length").parse().unwrap();
        assert!(length < 1024 * 1024);
        header.clear();
        self.stream.read_line(&mut header).expect("read DAP separator");
        assert_eq!(header, "\r\n");
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body).expect("read DAP body");
        serde_json::from_slice(&body).expect("decode DAP body")
    }
}
