//! RFC 6455 WebSocket frame encoder and incremental decoder.

pub(crate) const MAX_WS_MESSAGE_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_CONTROL_PAYLOAD_BYTES: usize = 125;

pub(crate) const OP_CONT: u8 = 0x0;
pub(crate) const OP_TEXT: u8 = 0x1;
pub(crate) const OP_BINARY: u8 = 0x2;
pub(crate) const OP_CLOSE: u8 = 0x8;
pub(crate) const OP_PING: u8 = 0x9;
pub(crate) const OP_PONG: u8 = 0xA;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DecodedFrame {
    Text(String),
    Binary(Vec<u8>),
    Close { code: u16, reason: String },
    Ping(Vec<u8>),
    Pong(Vec<u8>),
}

pub(crate) fn encode_client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Result<Vec<u8>, String> {
    if opcode >= 0x8 && payload.len() > MAX_CONTROL_PAYLOAD_BYTES {
        return Err("WebSocket control frame payload exceeds 125 bytes".into());
    }
    if payload.len() > MAX_WS_MESSAGE_BYTES {
        return Err("WebSocket message exceeds 1 MiB limit".into());
    }

    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len <= 125 {
        out.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        out.push(b ^ mask[i & 3]);
    }
    Ok(out)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FrameError {
    pub(crate) close_code: u16,
    pub(crate) message: String,
}

impl FrameError {
    fn protocol(msg: impl Into<String>) -> Self {
        Self { close_code: 1002, message: msg.into() }
    }

    fn invalid_utf8(msg: impl Into<String>) -> Self {
        Self { close_code: 1007, message: msg.into() }
    }

    fn too_large(msg: impl Into<String>) -> Self {
        Self { close_code: 1009, message: msg.into() }
    }
}

pub(crate) fn encode_close_payload(code: u16, reason: &str) -> Result<Vec<u8>, String> {
    if !is_valid_send_close_code(code) {
        return Err(format!("Invalid WebSocket close code: {code}"));
    }
    if 2 + reason.len() > MAX_CONTROL_PAYLOAD_BYTES {
        return Err("WebSocket close reason exceeds 123 bytes".into());
    }
    let mut payload = Vec::with_capacity(2 + reason.len());
    payload.extend_from_slice(&code.to_be_bytes());
    payload.extend_from_slice(reason.as_bytes());
    Ok(payload)
}

pub(crate) fn is_valid_app_close_code(code: u16) -> bool {
    code == 1000 || (3000..=4999).contains(&code)
}

pub(crate) fn is_valid_send_close_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999)
}

pub(crate) fn is_valid_recv_close_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999)
}

#[derive(Default)]
pub(crate) struct FrameDecoder {
    frag_opcode: Option<u8>,
    frag_buf: Vec<u8>,
}

impl FrameDecoder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn parse_one(&mut self, buf: &mut Vec<u8>) -> Result<Option<DecodedFrame>, FrameError> {
        if buf.len() < 2 {
            return Ok(None);
        }
        let b0 = buf[0];
        let b1 = buf[1];
        let fin = (b0 & 0x80) != 0;
        if (b0 & 0x70) != 0 {
            return Err(FrameError::protocol("WebSocket frame has unsupported RSV bits set"));
        }
        let opcode = b0 & 0x0f;
        let masked = (b1 & 0x80) != 0;
        if masked {
            return Err(FrameError::protocol("Server WebSocket frame must not be masked"));
        }
        if !matches!(opcode, OP_CONT | OP_TEXT | OP_BINARY | OP_CLOSE | OP_PING | OP_PONG) {
            return Err(FrameError::protocol(format!("Unsupported WebSocket opcode: {opcode:#x}")));
        }

        let is_control = opcode >= 0x8;
        let (header_len, payload_len) = match b1 & 0x7f {
            n @ 0..=125 => (2usize, n as usize),
            126 => {
                if buf.len() < 4 {
                    return Ok(None);
                }
                let len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
                (4usize, len)
            }
            _ => {
                if buf.len() < 10 {
                    return Ok(None);
                }
                let raw_len = u64::from_be_bytes([
                    buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8], buf[9],
                ]);
                if (raw_len >> 63) != 0 || raw_len > MAX_WS_MESSAGE_BYTES as u64 {
                    return Err(FrameError::too_large("WebSocket frame exceeds 1 MiB limit"));
                }
                (10usize, raw_len as usize)
            }
        };

        if is_control {
            if !fin {
                return Err(FrameError::protocol("Fragmented WebSocket control frame is invalid"));
            }
            if payload_len > MAX_CONTROL_PAYLOAD_BYTES {
                return Err(FrameError::protocol("WebSocket control frame exceeds 125 bytes"));
            }
        }
        if payload_len > MAX_WS_MESSAGE_BYTES {
            return Err(FrameError::too_large("WebSocket frame exceeds 1 MiB limit"));
        }
        let total = header_len + payload_len;
        if buf.len() < total {
            return Ok(None);
        }

        let payload: Vec<u8> = buf.drain(..total).skip(header_len).collect();
        self.handle_frame(fin, opcode, payload)
    }

    fn handle_frame(
        &mut self,
        fin: bool,
        opcode: u8,
        payload: Vec<u8>,
    ) -> Result<Option<DecodedFrame>, FrameError> {
        match opcode {
            OP_PING => Ok(Some(DecodedFrame::Ping(payload))),
            OP_PONG => Ok(Some(DecodedFrame::Pong(payload))),
            OP_CLOSE => decode_close(&payload).map(Some),
            OP_CONT => {
                let Some(start_op) = self.frag_opcode else {
                    return Err(FrameError::protocol("Unexpected WebSocket continuation frame"));
                };
                if self.frag_buf.len().saturating_add(payload.len()) > MAX_WS_MESSAGE_BYTES {
                    return Err(FrameError::too_large("Fragmented WebSocket message exceeds 1 MiB limit"));
                }
                self.frag_buf.extend_from_slice(&payload);
                if fin {
                    self.frag_opcode = None;
                    let assembled = std::mem::take(&mut self.frag_buf);
                    finish_data_frame(start_op, assembled).map(Some)
                } else {
                    Ok(None)
                }
            }
            OP_TEXT | OP_BINARY => {
                if self.frag_opcode.is_some() {
                    return Err(FrameError::protocol(
                        "Received new WebSocket data frame before continuation finished",
                    ));
                }
                if fin {
                    finish_data_frame(opcode, payload).map(Some)
                } else {
                    self.frag_opcode = Some(opcode);
                    self.frag_buf = payload;
                    Ok(None)
                }
            }
            _ => Err(FrameError::protocol(format!("Unsupported WebSocket opcode: {opcode:#x}"))),
        }
    }
}

fn finish_data_frame(opcode: u8, data: Vec<u8>) -> Result<DecodedFrame, FrameError> {
    if opcode == OP_TEXT {
        let text = String::from_utf8(data)
            .map_err(|_| FrameError::invalid_utf8("WebSocket text frame is not valid UTF-8"))?;
        Ok(DecodedFrame::Text(text))
    } else {
        Ok(DecodedFrame::Binary(data))
    }
}

fn decode_close(payload: &[u8]) -> Result<DecodedFrame, FrameError> {
    if payload.is_empty() {
        return Ok(DecodedFrame::Close { code: 1005, reason: String::new() });
    }
    if payload.len() == 1 {
        return Err(FrameError::protocol("WebSocket close frame payload length 1 is invalid"));
    }
    let code = u16::from_be_bytes([payload[0], payload[1]]);
    if !is_valid_recv_close_code(code) {
        return Err(FrameError::protocol(format!("Invalid WebSocket close code received: {code}")));
    }
    let reason = String::from_utf8(payload[2..].to_vec())
        .map_err(|_| FrameError::invalid_utf8("WebSocket close reason is not valid UTF-8"))?;
    Ok(DecodedFrame::Close { code, reason })
}
