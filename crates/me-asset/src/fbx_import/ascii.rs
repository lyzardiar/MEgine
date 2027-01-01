//! Clean ASCII FBX parser handling comments, strings, numbers, `*N { a: ... }` arrays, and nested blocks.

use super::{FbxNode, FbxProp};
use crate::AssetError;

const MAX_DEPTH: usize = 128;
const MAX_STRING_LEN: usize = 4 * 1024 * 1024;

pub(super) fn parse(text: &str) -> Result<Vec<FbxNode>, AssetError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut p = Parser { bytes: text.as_bytes(), pos: 0 };
    let mut nodes = Vec::new();
    while p.skip_ws_and_comments() {
        if p.peek() == Some(b'}') {
            return Err(err("unexpected '}' at top level of ASCII FBX"));
        }
        nodes.push(p.parse_node(0)?);
    }
    Ok(nodes)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws_and_comments(&mut self) -> bool {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else if b == b';' {
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == b'\n' {
                        break;
                    }
                }
            } else {
                return true;
            }
        }
        false
    }

    fn skip_inline_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' || b == b'\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_node(&mut self, depth: usize) -> Result<FbxNode, AssetError> {
        if depth > MAX_DEPTH {
            return Err(err("ASCII FBX nesting depth limit exceeded"));
        }
        let name = self.read_ident()?;
        self.skip_inline_ws();
        if self.peek() != Some(b':') {
            return Err(err(format!("expected ':' after ASCII FBX node '{name}'")));
        }
        self.pos += 1;

        let mut props = Vec::new();
        let mut children = Vec::new();
        loop {
            self.skip_inline_ws();
            match self.peek() {
                None => break,
                Some(b'\n') => {
                    self.pos += 1;
                    // Look ahead past blank/comment lines for a continuation `{`.
                    let saved = self.pos;
                    if self.skip_ws_and_comments() && self.peek() == Some(b'{') {
                        self.pos += 1;
                        self.parse_children(&mut children, depth + 1)?;
                    } else {
                        self.pos = saved;
                    }
                    break;
                }
                Some(b';') => {
                    while let Some(c) = self.peek() {
                        self.pos += 1;
                        if c == b'\n' {
                            break;
                        }
                    }
                    break;
                }
                Some(b'{') => {
                    self.pos += 1;
                    self.parse_children(&mut children, depth + 1)?;
                    break;
                }
                Some(b',') => {
                    self.pos += 1;
                    // Allow line continuation after trailing comma.
                    self.skip_ws_and_comments();
                }
                Some(b'}') => break,
                Some(_) => {
                    props.push(self.parse_prop()?);
                }
            }
        }
        Ok(FbxNode { name, props, children })
    }

    fn parse_children(&mut self, out: &mut Vec<FbxNode>, depth: usize) -> Result<(), AssetError> {
        loop {
            if !self.skip_ws_and_comments() {
                return Err(err("unterminated '{' block in ASCII FBX"));
            }
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(());
            }
            out.push(self.parse_node(depth)?);
        }
    }

    fn parse_prop(&mut self) -> Result<FbxProp, AssetError> {
        match self.peek() {
            Some(b'"') => Ok(FbxProp::Str(self.read_string()?)),
            Some(b'*') => self.read_array(),
            Some(b'-' | b'+' | b'0'..=b'9' | b'.') => self.read_number(),
            Some(_) => {
                let tok = self.read_ident()?;
                Ok(FbxProp::Str(tok))
            }
            None => Err(err("unexpected EOF parsing ASCII FBX property")),
        }
    }

    fn read_ident(&mut self) -> Result<String, AssetError> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'|' || b == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(err("expected identifier in ASCII FBX"));
        }
        Ok(std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| err("invalid UTF-8 identifier in ASCII FBX"))?
            .to_owned())
    }

    fn read_string(&mut self) -> Result<String, AssetError> {
        self.pos += 1; // opening quote
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'"' {
                let s = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| err("invalid UTF-8 string in ASCII FBX"))?
                    .to_owned();
                self.pos += 1;
                return Ok(s);
            }
            if self.pos - start >= MAX_STRING_LEN {
                return Err(err("ASCII FBX string length limit exceeded"));
            }
            self.pos += 1;
        }
        Err(err("unterminated string in ASCII FBX"))
    }

    fn read_number(&mut self) -> Result<FbxProp, AssetError> {
        let start = self.pos;
        let mut is_float = false;
        while let Some(b) = self.peek() {
            match b {
                b'0'..=b'9' | b'-' | b'+' => self.pos += 1,
                b'.' | b'e' | b'E' => {
                    is_float = true;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| err("invalid number in ASCII FBX"))?;
        if is_float {
            let v: f64 = slice.parse().map_err(|_| err(format!("invalid float '{slice}'")))?;
            Ok(FbxProp::F64(v))
        } else if let Ok(v) = slice.parse::<i64>() {
            Ok(FbxProp::I64(v))
        } else {
            let v: f64 = slice.parse().map_err(|_| err(format!("invalid number '{slice}'")))?;
            Ok(FbxProp::F64(v))
        }
    }

    fn read_array(&mut self) -> Result<FbxProp, AssetError> {
        self.pos += 1; // '*'
        let count_start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        let count_str = std::str::from_utf8(&self.bytes[count_start..self.pos])
            .map_err(|_| err("invalid array length in ASCII FBX"))?;
        let count: usize = count_str.parse().map_err(|_| err("invalid array length in ASCII FBX"))?;
        if !self.skip_ws_and_comments() || self.peek() != Some(b'{') {
            return Err(err("expected '{' after ASCII FBX array count"));
        }
        self.pos += 1;
        if !self.skip_ws_and_comments() || self.peek() != Some(b'a') {
            return Err(err("expected 'a:' inside ASCII FBX array"));
        }
        self.pos += 1;
        self.skip_inline_ws();
        if self.peek() != Some(b':') {
            return Err(err("expected ':' after 'a' in ASCII FBX array"));
        }
        self.pos += 1;

        let cap = count.min(4096);
        let mut floats: Vec<f64> = Vec::new();
        let mut ints: Vec<i64> = Vec::with_capacity(cap);
        let mut any_float = false;
        loop {
            if !self.skip_ws_and_comments() {
                return Err(err("unterminated ASCII FBX array"));
            }
            match self.peek() {
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                Some(b',') => self.pos += 1,
                Some(_) => {
                    let num = self.read_number()?;
                    match num {
                        FbxProp::F64(v) => {
                            if !any_float {
                                any_float = true;
                                floats.reserve(ints.len().max(cap));
                                floats.extend(ints.drain(..).map(|i| i as f64));
                            }
                            floats.push(v);
                        }
                        FbxProp::I64(v) => {
                            if any_float {
                                floats.push(v as f64);
                            } else {
                                ints.push(v);
                            }
                        }
                        _ => return Err(err("non-numeric entry in ASCII FBX array")),
                    }
                }
                None => return Err(err("unterminated ASCII FBX array")),
            }
        }
        if any_float {
            Ok(FbxProp::F64Array(floats))
        } else {
            Ok(FbxProp::I64Array(ints))
        }
    }
}

fn err(msg: impl Into<String>) -> AssetError {
    AssetError::Gltf(msg.into())
}
