//! Pure-Rust JSON envelope encoder/decoder and strict base64 helper (zero `serde_json`).

use super::{MAX_THUMBNAIL_BYTES, SlotRecord};
use crate::sourcemap::json::quote;
use std::fmt::Write as _;

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(super) fn encode(record: &SlotRecord) -> Vec<u8> {
    let thumbnail_bytes = record.thumbnail.as_deref().map_or(0, <[u8]>::len);
    let has_thumbnail = thumbnail_bytes > 0;
    let mut out = String::with_capacity(256 + record.data_json.len() + thumbnail_bytes * 4 / 3);
    out.push('{');
    let _ = write!(out, "\"format\":{},", record.format);
    let _ = write!(out, "\"slot\":{},", quote(&record.slot));
    let _ = write!(out, "\"schemaVersion\":{},", record.schema_version);
    out.push_str("\"appVersion\":");
    match record.app_version.as_deref() {
        Some(version) => out.push_str(&quote(version)),
        None => out.push_str("null"),
    }
    let _ = write!(out, ",\"updatedAt\":{},", record.updated_at);
    let _ = write!(out, "\"sizeBytes\":{},", record.data_json.len());
    let _ = write!(out, "\"hasThumbnail\":{},", has_thumbnail);
    let _ = write!(out, "\"thumbnailBytes\":{},", thumbnail_bytes);
    out.push_str("\"thumbnail\":");
    match record.thumbnail.as_deref() {
        Some(bytes) if !bytes.is_empty() => {
            out.push('"');
            encode_base64_into(bytes, &mut out);
            out.push('"');
        }
        _ => out.push_str("null"),
    }
    let _ = write!(out, ",\"checksum\":{},", quote(&record.checksum));
    let _ = write!(out, "\"data\":{}", quote(&record.data_json));
    out.push('}');
    out.into_bytes()
}

pub(super) fn decode(bytes: &[u8]) -> Result<SlotRecord, &'static str> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Save slot is not valid UTF-8")?;
    let mut reader = Reader(text);
    reader.require('{')?;

    let mut format = None;
    let mut slot = None;
    let mut schema_version = None;
    let mut app_version: Option<Option<String>> = None;
    let mut updated_at = None;
    let mut size_bytes = None;
    let mut has_thumbnail = None;
    let mut thumbnail_bytes = None;
    let mut thumbnail: Option<Option<Vec<u8>>> = None;
    let mut checksum = None;
    let mut data_json = None;

    if !reader.take('}') {
        loop {
            let key = reader.string()?;
            reader.require(':')?;
            match key.as_str() {
                "format" if format.is_none() => format = Some(reader.u32()?),
                "slot" if slot.is_none() => slot = Some(reader.string()?),
                "schemaVersion" if schema_version.is_none() => schema_version = Some(reader.u32()?),
                "appVersion" if app_version.is_none() => app_version = Some(reader.nullable_string()?),
                "updatedAt" if updated_at.is_none() => updated_at = Some(reader.u64()?),
                "sizeBytes" if size_bytes.is_none() => size_bytes = Some(reader.u64()?),
                "hasThumbnail" if has_thumbnail.is_none() => has_thumbnail = Some(reader.bool()?),
                "thumbnailBytes" if thumbnail_bytes.is_none() => thumbnail_bytes = Some(reader.u64()?),
                "thumbnail" if thumbnail.is_none() => {
                    thumbnail = Some(match reader.nullable_string()? {
                        Some(encoded) => Some(decode_base64(&encoded)?),
                        None => None,
                    });
                }
                "checksum" if checksum.is_none() => checksum = Some(reader.string()?),
                "data" if data_json.is_none() => data_json = Some(reader.string()?),
                _ => return Err("Unexpected or duplicate save slot field"),
            }
            if reader.take('}') { break; }
            reader.require(',')?;
        }
    }
    reader.finish()?;

    let format = format.ok_or("Missing save slot format")?;
    let slot = slot.ok_or("Missing save slot name")?;
    let schema_version = schema_version.ok_or("Missing save slot schemaVersion")?;
    let app_version = app_version.ok_or("Missing save slot appVersion")?;
    let updated_at = updated_at.ok_or("Missing save slot updatedAt")?;
    let size_bytes = size_bytes.ok_or("Missing save slot sizeBytes")?;
    let has_thumbnail = has_thumbnail.ok_or("Missing save slot hasThumbnail")?;
    let thumbnail_bytes = thumbnail_bytes.ok_or("Missing save slot thumbnailBytes")?;
    let thumbnail = thumbnail.ok_or("Missing save slot thumbnail")?;
    let checksum = checksum.ok_or("Missing save slot checksum")?;
    let data_json = data_json.ok_or("Missing save slot data")?;

    if size_bytes != data_json.len() as u64 {
        return Err("Save slot sizeBytes does not match payload");
    }
    let actual_thumb_len = thumbnail.as_deref().map_or(0, <[u8]>::len);
    if has_thumbnail != (actual_thumb_len > 0) || thumbnail_bytes != actual_thumb_len as u64 {
        return Err("Save slot thumbnail metadata does not match payload");
    }

    Ok(SlotRecord { format, slot, updated_at, schema_version, app_version, thumbnail, data_json, checksum })
}

pub(super) fn encode_base64_into(input: &[u8], out: &mut String) {
    let mut chunks = input.chunks_exact(3);
    for chunk in chunks.by_ref() {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(B64_ALPHABET[(n >> 18) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[(n & 0x3f) as usize] as char);
    }
    match chunks.remainder() {
        [a] => {
            let n = u32::from(*a) << 16;
            out.push(B64_ALPHABET[(n >> 18) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
            out.push_str("==");
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(B64_ALPHABET[(n >> 18) as usize] as char);
            out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
            out.push(B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
}

fn b64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(super) fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err("Invalid base64 thumbnail length");
    }
    let max_encoded = MAX_THUMBNAIL_BYTES.div_ceil(3) * 4;
    if bytes.len() > max_encoded {
        return Err("Base64 thumbnail exceeds maximum size");
    }
    let pad = bytes.iter().rev().take(2).take_while(|&&b| b == b'=').count();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3 - pad);
    let last_index = bytes.len() / 4 - 1;
    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let a = b64_value(chunk[0]).ok_or("Invalid base64 character")?;
        let b = b64_value(chunk[1]).ok_or("Invalid base64 character")?;
        if chunk[2] == b'=' {
            if idx != last_index || chunk[3] != b'=' || (b & 0x0f) != 0 {
                return Err("Invalid base64 padding");
            }
            out.push((a << 2) | (b >> 4));
            break;
        }
        let c = b64_value(chunk[2]).ok_or("Invalid base64 character")?;
        if chunk[3] == b'=' {
            if idx != last_index || (c & 0x03) != 0 {
                return Err("Invalid base64 padding");
            }
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            break;
        }
        let d = b64_value(chunk[3]).ok_or("Invalid base64 character")?;
        out.push((a << 2) | (b >> 4));
        out.push((b << 4) | (c >> 2));
        out.push((c << 6) | d);
    }
    if out.len() > MAX_THUMBNAIL_BYTES {
        return Err("Decoded thumbnail exceeds maximum size");
    }
    Ok(out)
}

struct Reader<'a>(&'a str);

impl<'a> Reader<'a> {
    fn skip_ws(&mut self) {
        self.0 = self.0.trim_start_matches([' ', '\n', '\r', '\t']);
    }

    fn finish(self) -> Result<(), &'static str> {
        self.0.trim_matches([' ', '\n', '\r', '\t']).is_empty().then_some(()).ok_or("Trailing JSON tokens")
    }

    fn take(&mut self, ch: char) -> bool {
        self.skip_ws();
        if let Some(rest) = self.0.strip_prefix(ch) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn require(&mut self, ch: char) -> Result<(), &'static str> {
        self.take(ch).then_some(()).ok_or("Malformed save slot JSON")
    }

    fn take_keyword(&mut self, keyword: &str) -> bool {
        self.skip_ws();
        if let Some(rest) = self.0.strip_prefix(keyword) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn bool(&mut self) -> Result<bool, &'static str> {
        if self.take_keyword("true") { Ok(true) }
        else if self.take_keyword("false") { Ok(false) }
        else { Err("Expected JSON boolean") }
    }

    fn u64(&mut self) -> Result<u64, &'static str> {
        self.skip_ws();
        let end = self.0.bytes().take_while(u8::is_ascii_digit).count();
        let digits = self.0.get(..end)
            .filter(|s| !s.is_empty() && (s.len() == 1 || !s.starts_with('0')))
            .ok_or("Expected JSON unsigned integer")?;
        let value = digits.parse::<u64>().map_err(|_| "JSON integer out of range")?;
        self.0 = &self.0[end..];
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, &'static str> {
        u32::try_from(self.u64()?).map_err(|_| "JSON u32 out of range")
    }

    fn nullable_string(&mut self) -> Result<Option<String>, &'static str> {
        if self.take_keyword("null") { return Ok(None); }
        self.string().map(Some)
    }

    fn string(&mut self) -> Result<String, &'static str> {
        self.require('"')?;
        let mut output = String::new();
        while let Some(ch) = self.0.chars().next() {
            self.0 = &self.0[ch.len_utf8()..];
            match ch {
                '"' => return Ok(output),
                '\\' => output.push(self.escape()?),
                '\u{0}'..='\u{1f}' => return Err("Control character inside JSON string"),
                _ => output.push(ch),
            }
        }
        Err("Unclosed JSON string")
    }

    fn escape(&mut self) -> Result<char, &'static str> {
        let ch = self.0.as_bytes().first().copied().ok_or("Missing JSON escape")?;
        if !ch.is_ascii() { return Err("Invalid JSON escape"); }
        self.0 = &self.0[1..];
        Ok(match ch {
            b'"' | b'\\' | b'/' => ch as char,
            b'b' => '\u{8}', b'f' => '\u{c}', b'n' => '\n', b'r' => '\r', b't' => '\t',
            b'u' => {
                let first = self.hex_unit()?;
                let units = if (0xd800..=0xdbff).contains(&first) {
                    self.0 = self.0.strip_prefix("\\u").ok_or("Missing low surrogate")?;
                    [first, self.hex_unit()?]
                } else {
                    [first, 0]
                };
                char::decode_utf16(units).next().and_then(Result::ok).ok_or("Invalid Unicode escape")?
            }
            _ => return Err("Invalid JSON escape"),
        })
    }

    fn hex_unit(&mut self) -> Result<u16, &'static str> {
        let digits = self.0.get(..4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("Invalid Unicode escape")?;
        self.0 = &self.0[4..];
        u16::from_str_radix(digits, 16).map_err(|_| "Invalid Unicode escape")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_rejects_bad_padding_and_round_trips_all_remainders() {
        for sample in [&b"a"[..], b"ab", b"abc", b"hello\0\xffworld"] {
            let mut enc = String::new();
            encode_base64_into(sample, &mut enc);
            assert_eq!(decode_base64(&enc).unwrap(), sample);
        }
        for bad in ["", "a", "ab==", "ab====", "AA=A", "AB==", "a*=="] {
            assert!(decode_base64(bad).is_err(), "{bad}");
        }
    }
}
