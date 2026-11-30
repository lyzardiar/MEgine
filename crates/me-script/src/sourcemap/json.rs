use super::SourceMapError;
use std::fmt::Write;

pub(super) fn quote(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' | '\\' => { result.push('\\'); result.push(ch); }
            '\u{0}'..='\u{1f}' => { let _ = write!(result, "\\u{:04x}", ch as u32); }
            _ => result.push(ch),
        }
    }
    result.push('"');
    result
}

pub(super) fn map_fields(input: &str) -> Result<(String, String, String, usize), SourceMapError> {
    let mut input = Json(input);
    input.require('{')?;
    let mut version = false;
    let (mut file, mut sources, mut names, mut mappings) = (None, None, None, None);
    if !input.take('}') {
        loop {
            let key = input.string()?;
            input.require(':')?;
            match key.as_str() {
                "version" if !version => { input.require('3')?; version = true; }
                "file" if file.is_none() => file = Some(input.string()?),
                "sources" if sources.is_none() => sources = Some(input.strings()?),
                "names" if names.is_none() => names = Some(input.strings()?.len()),
                "mappings" if mappings.is_none() => mappings = Some(input.string()?),
                "version" | "file" | "sources" | "names" | "mappings" => return Err(SourceMapError("duplicate map property")),
                _ => input.skip_value(0)?,
            }
            if input.take('}') { break; }
            input.require(',')?;
        }
    }
    let [source] = sources.as_deref().unwrap_or_default() else { return Err(SourceMapError("expected one source")); };
    if !version || !input.0.trim().is_empty() { return Err(SourceMapError("expected a version 3 object")); }
    Ok((file.unwrap_or_default(), source.clone(), mappings.ok_or(SourceMapError("missing mappings"))?, names.unwrap_or(0)))
}

struct Json<'a>(&'a str);

impl Json<'_> {
    fn take(&mut self, ch: char) -> bool {
        self.0 = self.0.trim_start_matches([' ', '\n', '\r', '\t']);
        if let Some(rest) = self.0.strip_prefix(ch) { self.0 = rest; return true; }
        false
    }

    fn require(&mut self, ch: char) -> Result<(), SourceMapError> {
        self.take(ch).then_some(()).ok_or(SourceMapError("malformed JSON"))
    }

    fn string(&mut self) -> Result<String, SourceMapError> {
        self.require('"')?;
        let mut output = String::new();
        while let Some(ch) = self.0.chars().next() {
            self.0 = &self.0[ch.len_utf8()..];
            match ch {
                '"' => return Ok(output),
                '\\' => output.push(self.escape()?),
                '\u{0}'..='\u{1f}' => return Err(SourceMapError("control character inside JSON string")),
                _ => output.push(ch),
            }
        }
        Err(SourceMapError("unclosed JSON string"))
    }

    fn escape(&mut self) -> Result<char, SourceMapError> {
        let ch = self.0.as_bytes().first().copied().ok_or(SourceMapError("missing escape"))?;
        if !ch.is_ascii() { return Err(SourceMapError("invalid JSON escape")); }
        self.0 = &self.0[1..];
        Ok(match ch {
            b'"' | b'\\' | b'/' => ch as char,
            b'b' => '\u{8}', b'f' => '\u{c}', b'n' => '\n', b'r' => '\r', b't' => '\t',
            b'u' => {
                let first = self.hex_unit()?;
                let units = if (0xd800..=0xdbff).contains(&first) {
                    self.0 = self.0.strip_prefix("\\u").ok_or(SourceMapError("missing low surrogate"))?;
                    [first, self.hex_unit()?]
                } else {
                    [first, 0]
                };
                char::decode_utf16(units).next().and_then(Result::ok).ok_or(SourceMapError("invalid Unicode escape"))?
            }
            _ => return Err(SourceMapError("invalid JSON escape")),
        })
    }

    fn hex_unit(&mut self) -> Result<u16, SourceMapError> {
        let digits = self.0.get(..4).filter(|digits| digits.bytes().all(|ch| ch.is_ascii_hexdigit())).ok_or(SourceMapError("invalid Unicode escape"))?;
        self.0 = &self.0[4..];
        u16::from_str_radix(digits, 16).map_err(|_| SourceMapError("invalid Unicode escape"))
    }

    fn strings(&mut self) -> Result<Vec<String>, SourceMapError> {
        self.require('[')?;
        let mut values = Vec::new();
        while !self.take(']') {
            if !values.is_empty() { self.require(',')?; }
            values.push(self.string()?);
        }
        Ok(values)
    }

    fn skip_value(&mut self, depth: u8) -> Result<(), SourceMapError> {
        if depth == 32 { return Err(SourceMapError("JSON nesting limit")); }
        let object = self.take('{');
        if object || self.take('[') {
            let end = if object { '}' } else { ']' };
            if self.take(end) { return Ok(()); }
            loop {
                if object { self.string()?; self.require(':')?; }
                self.skip_value(depth + 1)?;
                if self.take(end) { return Ok(()); }
                self.require(',')?;
            }
        }
        if self.0.starts_with('"') { return self.string().map(drop); }
        let end = self.0.find([',', ']', '}', ' ', '\n', '\r', '\t']).unwrap_or(self.0.len());
        let value = &self.0[..end];
        if !matches!(value, "null" | "true" | "false") && (value.starts_with('+') || value.parse::<f64>().map_or(true, |number| !number.is_finite())) {
            return Err(SourceMapError("invalid JSON value"));
        }
        self.0 = &self.0[end..];
        Ok(())
    }
}
