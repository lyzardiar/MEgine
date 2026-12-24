//! Source Map v3 for a single project module. Public coordinates are 1-based UTF-16.
pub(crate) mod json;

use std::collections::BTreeMap;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Segment {
    pub generated: u32,
    pub original: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("invalid SourceMap v3: {0}")]
pub struct SourceMapError(pub(crate) &'static str);

#[derive(Clone, Debug)]
pub struct SourceMapV3 {
    file: String,
    source: String,
    lines: Vec<Vec<Segment>>,
    reverse: BTreeMap<u32, Vec<(u32, u32, usize)>>,
}

impl SourceMapV3 {
    pub(crate) fn new(file: String, source: String, lines: Vec<Vec<Segment>>) -> Self {
        let mut reverse = BTreeMap::<_, Vec<_>>::new();
        for (line, segments) in lines.iter().enumerate() {
            for (index, segment) in segments.iter().enumerate() {
                if let Some((original_line, original_col)) = segment.original {
                    reverse.entry(original_line).or_default().push((original_col, line as u32, index));
                }
            }
        }
        for row in reverse.values_mut() { row.sort_unstable(); }
        Self { file, source, lines, reverse }
    }

    pub fn source(&self) -> &str { &self.source }

    pub(crate) fn original_line(&self, line: u32) -> Option<u32> {
        self.lines.get(line.checked_sub(1)? as usize)?.iter().find_map(|s| s.original)?.0.checked_add(1)
    }

    pub fn original_position(&self, line: u32, col: u32) -> Option<(u32, u32)> {
        let row = self.lines.get(line.checked_sub(1)? as usize)?;
        let col = col.checked_sub(1)?;
        let index = row.partition_point(|segment| segment.generated <= col).checked_sub(1)?;
        let segment = row[index];
        let (original_line, original_col) = segment.original?;
        let offset = if is_pinned(row, index) { 0 } else { col - segment.generated };
        Some((original_line.checked_add(1)?, original_col.checked_add(offset)?.checked_add(1)?))
    }

    pub fn generated_position(&self, line: u32, col: u32) -> Option<(u32, u32)> {
        let row = self.reverse.get(&line.checked_sub(1)?)?;
        let col = col.checked_sub(1)?;
        let end = row.partition_point(|entry| entry.0 <= col);
        let &(original_col, _, _) = row.get(end.checked_sub(1)?)?;
        let start = row.partition_point(|entry| entry.0 < original_col);
        let delta = col - original_col;
        for &(_, generated_line, index) in &row[start..end] {
            let generated = &self.lines[generated_line as usize];
            let next_col = generated[index].generated.checked_add(delta)?;
            if delta != 0 && (is_pinned(generated, index) || generated.get(index + 1).is_some_and(|next| next_col >= next.generated)) {
                continue;
            }
            return Some((generated_line + 1, next_col.checked_add(1)?));
        }
        None
    }

    pub fn to_json(&self) -> String {
        let (mut original_line, mut original_col) = (0, 0);
        let mut mappings = String::new();
        for (row, segments) in self.lines.iter().enumerate() {
            if row != 0 { mappings.push(';'); }
            let mut generated = 0;
            for (index, segment) in segments.iter().enumerate() {
                if index != 0 { mappings.push(','); }
                push_vlq(&mut mappings, i64::from(segment.generated) - generated);
                generated = i64::from(segment.generated);
                if let Some((line, col)) = segment.original {
                    push_vlq(&mut mappings, 0);
                    push_vlq(&mut mappings, i64::from(line) - original_line);
                    push_vlq(&mut mappings, i64::from(col) - original_col);
                    (original_line, original_col) = (i64::from(line), i64::from(col));
                }
            }
        }
        format!(r#"{{"version":3,"file":{},"sources":[{}],"names":[],"mappings":"{mappings}"}}"#, json::quote(&self.file), json::quote(&self.source))
    }

    pub fn from_json(input: &str) -> Result<Self, SourceMapError> {
        Self::decode(input, false)
    }

    /// TypeScript may emit several original positions at the same generated
    /// column (notably at emitted decorator boundaries). This diagnostic lookup
    /// chooses the last mapping at the boundary. Each original delta must still
    /// be decoded relative to the preceding entry, including the overwritten one.
    pub(crate) fn from_creator_json(input: &str) -> Result<Self, SourceMapError> {
        Self::decode(input, true)
    }

    fn decode(input: &str, allow_coincident: bool) -> Result<Self, SourceMapError> {
        let (file, source, mappings, names) = json::map_fields(input)?;
        let line_count = mappings.bytes().filter(|&ch| ch == b';').count() + 1;
        let (mut original_line, mut original_col, mut name_index) = (0, 0, 0);
        let mut lines = Vec::with_capacity(line_count);
        for row in mappings.split(';') {
            let mut segments = Vec::new();
            let mut generated = 0;
            if !row.is_empty() {
                for encoded in row.split(',') {
                    let mut encoded = encoded.bytes();
                    let next = add_delta(generated, read_vlq(&mut encoded)?)?;
                    let coincident = !segments.is_empty() && next == generated;
                    if next < generated || (coincident && !allow_coincident) { return Err(SourceMapError("unordered generated columns")); }
                    generated = next;
                    let original = if encoded.len() == 0 {
                        None
                    } else {
                        if read_vlq(&mut encoded)? != 0 { return Err(SourceMapError("expected source index zero")); }
                        original_line = add_delta(original_line, read_vlq(&mut encoded)?)?;
                        original_col = add_delta(original_col, read_vlq(&mut encoded)?)?;
                        if encoded.len() != 0 {
                            name_index = add_delta(name_index, read_vlq(&mut encoded)?)?;
                            if name_index as usize >= names || encoded.len() != 0 { return Err(SourceMapError("invalid name field")); }
                        }
                        Some((original_line, original_col))
                    };
                    if coincident { segments.pop(); }
                    segments.push(Segment { generated, original });
                }
            }
            lines.push(segments);
        }
        Ok(Self::new(file, source, lines))
    }
}

fn is_pinned(row: &[Segment], index: usize) -> bool {
    row.get(index + 1).is_some_and(|next| next.original == row[index].original)
}

fn add_delta(value: u32, delta: i64) -> Result<u32, SourceMapError> {
    u32::try_from(i64::from(value) + delta).map_err(|_| SourceMapError("coordinate overflow"))
}

fn push_vlq(output: &mut String, value: i64) {
    let mut bits = (value.unsigned_abs() << 1) | u64::from(value < 0);
    loop {
        let digit = (bits & 31) as usize;
        bits >>= 5;
        output.push(BASE64[digit | if bits == 0 { 0 } else { 32 }] as char);
        if bits == 0 { break; }
    }
}

fn read_vlq(encoded: &mut impl Iterator<Item = u8>) -> Result<i64, SourceMapError> {
    let mut bits = 0;
    for shift in (0..35).step_by(5) {
        let ch = encoded.next().ok_or(SourceMapError("truncated VLQ"))?;
        let digit = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(SourceMapError("invalid Base64 digit")),
        };
        bits |= i64::from(digit & 31) << shift;
        if digit & 32 == 0 {
            let magnitude = bits >> 1;
            return Ok(if bits & 1 == 0 { magnitude } else { -magnitude });
        }
    }
    Err(SourceMapError("VLQ overflow"))
}
