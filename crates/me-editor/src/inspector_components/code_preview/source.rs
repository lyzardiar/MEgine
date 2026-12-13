//! All source I/O and line indexing happens on the single preview worker.
use super::{BLOCKED, FileStamp, Key, Snapshot, UNAVAILABLE};
use std::{fs::File, io::Read, path::Component, sync::Arc};

const LIMIT: usize = 128 * 1024;
const MAX_ROWS: usize = 8192;
const CHANGED: &str = "File changed · retrying";
const BINARY: &str = "Binary or non-UTF-8";

pub(super) struct Preview {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

pub(super) struct Row {
    pub line: usize,
    pub continuation: bool,
    pub text: String,
}

pub(super) struct Reuse {
    digest: blake3::Hash,
    truncated: bool,
    columns: usize,
    snapshot: Snapshot,
}

// The UI has checked the mount. Recheck the full project-relative path on
// the worker, holding ordinary directory handles through the bounded read.
fn open(key: &Key) -> Result<(Vec<File>, File), &'static str> {
    let relative = key.path.strip_prefix(&key.project).map_err(|_| BLOCKED)?;
    let checked = me_project::relative_path(relative).map_err(|_| BLOCKED)?;
    if checked != relative { return Err(BLOCKED); }
    let mut dir = key.project.clone();
    let mut pins = vec![me_project::pin_plain_directory(&dir).map_err(|_| BLOCKED)?];
    for part in relative.parent().ok_or(BLOCKED)?.components() {
        let Component::Normal(part) = part else { return Err(BLOCKED) };
        dir.push(part);
        pins.push(me_project::pin_plain_directory(&dir).map_err(|_| BLOCKED)?);
    }
    let file = me_project::open_plain_file(&key.path, false, false).map_err(|_| UNAVAILABLE)?;
    if FileStamp::from_open(&file) != Some(key.stamp) { return Err(CHANGED); }
    Ok((pins, file))
}

pub(super) fn load(key: &Key, reuse: &mut Option<Reuse>) -> Snapshot {
    let (_pins, file) = open(key)?;
    let len = key.stamp.len.min(LIMIT as u64) as usize;
    let mut bytes = vec![0; len];
    (&file).read_exact(&mut bytes).map_err(|_| UNAVAILABLE)?;
    let (_again, current) = open(key)?;
    if !me_project::same_open_file(&file, &current).unwrap_or(false)
        || FileStamp::from_open(&file) != Some(key.stamp)
    {
        return Err(CHANGED);
    }
    let truncated = key.stamp.len > LIMIT as u64;
    let digest = blake3::hash(&bytes);
    if let Some(last) = reuse.as_ref()
        && last.digest == digest && last.truncated == truncated && last.columns == key.columns
    {
        return last.snapshot.clone();
    }
    let snapshot = decode(&bytes, truncated, key.columns).map(Arc::new);
    *reuse = Some(Reuse { digest, truncated, columns: key.columns, snapshot: snapshot.clone() });
    snapshot
}

fn decode(bytes: &[u8], mut truncated: bool, columns: usize) -> Result<Preview, &'static str> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) if truncated && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).map_err(|_| BINARY)?
        }
        Err(_) => return Err(BINARY),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.chars().any(|ch| ch.is_control() && !matches!(ch, '\t' | '\n' | '\r')) {
        return Err(BINARY);
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut rows = Vec::new();
    'lines: for (index, line) in normalized.lines().enumerate() {
        let mut continuation = false;
        let mut used = 0;
        let mut part = String::new();
        // Use a conservative two cells for Unicode fallback fonts. Tabs are
        // expanded for display only, so even minified files can be read to the cap.
        for ch in line.chars().flat_map(|ch| {
            let (value, count) = if ch == '\t' { (' ', 4) } else { (ch, 1) };
            std::iter::repeat_n(value, count)
        }) {
            let cells = if ch.is_ascii() { 1 } else { 2 };
            if used + cells > columns {
                if rows.len() == MAX_ROWS { truncated = true; break 'lines; }
                rows.push(Row { line: index + 1, continuation, text: std::mem::take(&mut part) });
                continuation = true;
                used = 0;
            }
            used += cells;
            part.push(ch);
        }
        if rows.len() == MAX_ROWS { truncated = true; break; }
        rows.push(Row { line: index + 1, continuation, text: part });
    }
    let title = if truncated { "Source · truncated" }
        else if rows.is_empty() { "Empty file" }
        else { "Source · read only" };
    Ok(Preview { title, rows })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_wraps_utf8_tabs_crlf_and_blank_lines_without_losing_text() {
        let view = decode("\u{feff}\t中文\r\n\r\n123456789".as_bytes(), false, 4).unwrap();
        assert_eq!(view.rows.iter().map(|r| (r.line, r.continuation, r.text.as_str())).collect::<Vec<_>>(),
            [(1, false, "    "), (1, true, "中文"), (2, false, ""), (3, false, "1234"),
                (3, true, "5678"), (3, true, "9")]);
    }

    #[test]
    fn preview_distinguishes_empty_binary_invalid_and_truncated_utf8() {
        assert_eq!(decode(b"", false, 10).unwrap().title, "Empty file");
        for bad in [b"\0".as_slice(), b"\xff", b"\xe6\x88"] {
            assert_eq!(decode(bad, false, 10).err(), Some(BINARY));
        }
        let view = decode(b"ok\xe6\x88", true, 10).unwrap();
        assert_eq!(view.title, "Source · truncated");
        assert_eq!(view.rows[0].text, "ok");
        let many = decode(&vec![b'\n'; MAX_ROWS + 1], false, 10).unwrap();
        assert_eq!(many.rows.len(), MAX_ROWS);
        assert_eq!(many.title, "Source · truncated");
    }
}
