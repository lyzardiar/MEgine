use serde_json::{Value, json};
use std::{collections::VecDeque, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, TcpStream}, path::Path, time::{Duration, Instant}};

pub(crate) const DEADLINE: Duration = Duration::from_secs(12);

pub(crate) struct Client {
    stream: BufReader<TcpStream>,
    seq: u32,
    events: VecDeque<Message>,
}

pub(super) struct MessageTiming {
    pub received_at: Instant,
    pub parsed_at: Instant,
}

struct Message {
    value: Value,
    timing: MessageTiming,
}

pub(super) struct TimedResponse {
    pub body: Value,
    pub started_at: Instant,
    pub timing: MessageTiming,
}

impl TimedResponse {
    fn select(mut self, field: &str) -> Self {
        self.body = self.body[field].clone();
        self
    }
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
        self.timed_request(command, arguments).body
    }

    fn timed_request(&mut self, command: &str, arguments: Value) -> TimedResponse {
        let started_at = Instant::now();
        let Message { value, timing } = self.exchange(command, arguments);
        assert_eq!(value["success"], true, "DAP {command}: {value}");
        TimedResponse { body: value["body"].clone(), started_at, timing }
    }

    pub fn rejected(&mut self, command: &str, arguments: Value) {
        let result = self.exchange(command, arguments).value;
        assert_eq!(result["success"], false, "DAP {command}: {result}");
    }

    pub fn event(&mut self, name: &str) -> Value {
        self.timed_event(name).0
    }

    pub(super) fn timed_event(&mut self, name: &str) -> (Value, MessageTiming) {
        if let Some(index) = self.events.iter().position(|message| message.value["event"] == name) {
            let Message { value, timing } = self.events.remove(index).unwrap();
            return (value["body"].clone(), timing);
        }
        loop {
            let message = self.read();
            if message.value["event"] == name { return (message.value["body"].clone(), message.timing); }
            self.events.push_back(message);
        }
    }

    pub fn breakpoints(&mut self, path: &Path, lines: &[u32]) -> Value {
        self.request("setBreakpoints", json!({"source": {"path": path}, "lines": lines}))["breakpoints"].clone()
    }

    pub fn frames(&mut self) -> Value {
        self.timed_frames().body
    }

    pub(super) fn timed_frames(&mut self) -> TimedResponse {
        self.timed_request("stackTrace", json!({"threadId": 1})).select("stackFrames")
    }

    pub fn scopes(&mut self, frame: &Value) -> Value {
        self.timed_scopes(frame).body
    }

    pub(super) fn timed_scopes(&mut self, frame: &Value) -> TimedResponse {
        self.timed_request("scopes", json!({"frameId": frame["id"]})).select("scopes")
    }

    pub fn vars(&mut self, reference: &Value) -> Value {
        self.timed_vars(reference).body
    }

    pub(super) fn timed_vars(&mut self, reference: &Value) -> TimedResponse {
        self.timed_request("variables", json!({"variablesReference": reference})).select("variables")
    }

    pub fn resume(&mut self, command: &str) { self.request(command, json!({"threadId": 1})); }

    fn exchange(&mut self, command: &str, arguments: Value) -> Message {
        self.seq += 1;
        let body = json!({"seq": self.seq, "type": "request", "command": command, "arguments": arguments}).to_string();
        let writer = self.stream.get_mut();
        write!(writer, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write DAP request");
        loop {
            let message = self.read();
            if message.value["request_seq"] == self.seq { return message; }
            assert_eq!(message.value["type"], "event", "unexpected DAP response");
            self.events.push_back(message);
        }
    }

    fn read(&mut self) -> Message {
        let mut header = String::new();
        self.stream.read_line(&mut header).expect("read DAP header");
        let length: usize = header.trim().strip_prefix("Content-Length: ").expect("DAP Content-Length").parse().unwrap();
        assert!(length < 1024 * 1024);
        header.clear();
        self.stream.read_line(&mut header).expect("read DAP separator");
        assert_eq!(header, "\r\n");
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body).expect("read DAP body");
        let received_at = Instant::now();
        let value = serde_json::from_slice(&body).expect("decode DAP body");
        let parsed_at = Instant::now();
        Message { value, timing: MessageTiming { received_at, parsed_at } }
    }
}
