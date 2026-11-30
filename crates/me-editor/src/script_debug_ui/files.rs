use serde_json::{Value, json};
use std::{fs, io::{self, Write}, ops::Range, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

const ATTACH: &str = "Attach to MEngine Editor";
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), serial));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let result = file.write_all(bytes);
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() { let _ = fs::remove_file(temporary); }
    result
}

pub(super) struct SessionFile { path: PathBuf, bytes: Vec<u8> }

impl SessionFile {
    pub(super) fn publish(root: &Path, port: u16) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let path = root.join("Library/Temp/dap-session.json");
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory)?;
        if directory.canonicalize()? != directory { return Err(invalid("Session directory redirects outside Library/Temp")); }
        let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let bytes = serde_json::to_vec_pretty(&json!({"pid": std::process::id(), "host": "127.0.0.1", "port": port, "protocol": "dap", "session": serial}))?;
        write_atomic(&path, &bytes)?;
        Ok(Self { path, bytes })
    }
}

impl Drop for SessionFile {
    fn drop(&mut self) {
        if fs::read(&self.path).is_ok_and(|bytes| bytes == self.bytes) { let _ = fs::remove_file(&self.path); }
    }
}

pub(super) fn invalidate_cache(root: &Path) -> io::Result<()> {
    let root = root.canonicalize()?;
    let cache = root.join("Library/Cache/scripts");
    if !cache.try_exists()? { return Ok(()); }
    if cache.canonicalize()? != cache { return Err(invalid("Script cache directory redirects outside Library/Cache/scripts")); }
    for entry in fs::read_dir(cache)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let key = name.strip_suffix(".mjs.map").or_else(|| name.strip_suffix(".mjs"));
        if entry.file_type()?.is_file() && key.is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn rebuild_cache(root: &Path) -> io::Result<()> {
    invalidate_cache(root)?;
    let loader = me_script::CachedTsTranspileLoader::new(root).map_err(io::Error::other)?;
    let scripts = me_asset::ScriptAssetIndex::source_files(root).map_err(io::Error::other)?;
    let mut first_error = None;
    for (relative, path) in scripts {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
            && let Err(error) = loader.rebuild(None, &relative) {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), |error| Err(io::Error::other(error)))
}

pub(super) fn write_launch(root: &Path, port: u16) -> io::Result<()> {
    let root = root.canonicalize()?;
    let directory = root.join(".vscode");
    fs::create_dir_all(&directory)?;
    if !directory.canonicalize()?.starts_with(&root) { return Err(invalid(".vscode is outside the project")); }
    let path = directory.join("launch.json");
    let old = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => fs::read_to_string(&path)?,
        Ok(_) => return Err(invalid("launch.json must be a regular file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => "{\n  \"version\": \"0.2.0\",\n  \"configurations\": []\n}\n".into(),
        Err(error) => return Err(error),
    };
    let updated = merge_launch(&old, port)?;
    if updated != old { write_atomic(&path, updated.as_bytes())?; }
    Ok(())
}

fn invalid(message: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }

#[derive(Debug)]
struct Token { range: Range<usize>, kind: u8 }

fn lex(input: &str) -> io::Result<(Vec<Token>, Vec<Range<usize>>)> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut comments = Vec::new();
    let mut i = if input.starts_with('\u{feff}') { 3 } else { 0 };
    while let Some(&kind) = bytes.get(i) {
        let start = i;
        i += 1;
        match kind {
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            b'/' if bytes.get(i) == Some(&b'/') => {
                while bytes.get(i).is_some_and(|byte| !matches!(byte, b'\r' | b'\n')) { i += 1; }
                comments.push(start..i);
                continue;
            }
            b'/' if bytes.get(i) == Some(&b'*') => {
                let end = input[i + 1..].find("*/").ok_or_else(|| invalid("Unclosed launch.json block comment"))?;
                i += end + 3;
                comments.push(start..i);
                continue;
            }
            b'"' => {
                while let Some(&byte) = bytes.get(i) {
                    i += 1;
                    if byte == b'"' { break; }
                    if byte == b'\\' { i += 1; }
                }
                if i > bytes.len() { return Err(invalid("Unclosed launch.json string")); }
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {}
            _ => while bytes.get(i).is_some_and(|byte| !b" \r\n\t,]}:/".contains(byte)) { i += 1; },
        }
        tokens.push(Token { range: start..i, kind });
    }
    Ok((tokens, comments))
}

fn validate(input: &str, tokens: &[Token], comments: &[Range<usize>]) -> io::Result<Value> {
    let mut clean = input.as_bytes().to_vec();
    if input.starts_with('\u{feff}') { clean[..3].fill(b' '); }
    for range in comments { clean[range.clone()].fill(b' '); }
    for pair in tokens.windows(2) {
        if pair[0].kind == b',' && matches!(pair[1].kind, b'}' | b']') { clean[pair[0].range.start] = b' '; }
    }
    serde_json::from_slice(&clean).map_err(io::Error::other)
}

fn after_value(tokens: &[Token], start: usize) -> usize {
    if !matches!(tokens[start].kind, b'{' | b'[') { return start + 1; }
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(start) {
        match token.kind { b'{' | b'[' => depth += 1, b'}' | b']' => depth -= 1, _ => {} }
        if depth == 0 { return i + 1; }
    }
    unreachable!("JSONC validated first")
}

fn entries(tokens: &[Token], open: usize) -> Vec<(Range<usize>, Option<usize>)> {
    let mut i = open + 1;
    let mut entries = Vec::new();
    while !matches!(tokens[i].kind, b'}' | b']') {
        let value = if tokens[open].kind == b'{' { i + 2 } else { i };
        let end = after_value(tokens, value);
        let comma = (tokens[end].kind == b',').then_some(end);
        entries.push((i..end, comma));
        i = end + usize::from(comma.is_some());
    }
    entries
}

fn members(input: &str, tokens: &[Token], open: usize, name: &str) -> Vec<Range<usize>> {
    entries(tokens, open).into_iter().filter_map(|(entry, _)| {
        let key = serde_json::from_str::<String>(&input[tokens[entry.start].range.clone()]).ok()?;
        (key == name).then_some(entry.start + 2..entry.end)
    }).collect()
}

fn insertion(tokens: &[Token], open: usize) -> (usize, &'static str) {
    entries(tokens, open).last().map_or((tokens[open].range.end, ""), |(range, comma)|
        comma.map_or((tokens[range.end - 1].range.end, ","), |i| (tokens[i].range.end, "")))
}

pub(super) fn merge_launch(input: &str, port: u16) -> io::Result<String> {
    let (tokens, comments) = lex(input)?;
    let value = validate(input, &tokens, &comments)?;
    if !value.is_object() { return Err(invalid("launch.json must contain an object")); }
    let config = json!({"name": ATTACH, "type": "mengine-js", "request": "attach", "debugServer": port, "localRoot": "${workspaceFolder}"});
    let nl = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let arrays = members(input, &tokens, 0, "configurations");
    let single = |matches: &[Range<usize>]| if matches.len() > 1 { Err(invalid("Duplicate launch.json property")) } else { Ok(()) };
    single(&arrays)?;
    if let Some(array) = arrays.first() {
        let items = value["configurations"].as_array().ok_or_else(|| invalid("configurations must be an array"))?;
        let positions = entries(&tokens, array.start);
        let mut matching = items.iter().enumerate().filter(|(_, item)| item["name"] == ATTACH).map(|(i, _)| i);
        if let Some(first) = matching.next() {
            let object = positions[first].0.start;
            let mut missing = Vec::new();
            for (key, desired) in config.as_object().unwrap() {
                let found = members(input, &tokens, object, key);
                single(&found)?;
                if let Some(range) = found.first() {
                    if items[first][key] != *desired {
                        edits.push((tokens[range.start].range.clone(), desired.to_string()));
                        for token in &tokens[range.start + 1..range.end] { edits.push((token.range.clone(), String::new())); }
                    }
                } else { missing.push(format!("{}: {desired}", json!(key))); }
            }
            if !missing.is_empty() {
                let (at, comma) = insertion(&tokens, object);
                edits.push((at..at, format!("{comma}{nl}      {}", missing.join(&format!(",{nl}      ")))));
            }
            // Erase duplicate tokens and their following separator, retaining whitespace and comments.
            // A final preceding separator is legal JSONC and keeps adjacent comments in place.
            for index in matching {
                let (range, comma) = &positions[index];
                for token in tokens[range.clone()].iter().chain(comma.map(|i| &tokens[i])) { edits.push((token.range.clone(), String::new())); }
            }
        } else {
            let (at, comma) = insertion(&tokens, array.start);
            edits.push((at..at, format!("{comma}{nl}    {config}{nl}  ")));
        }
    } else {
        let (at, comma) = insertion(&tokens, 0);
        edits.push((at..at, format!("{comma}{nl}  \"configurations\": [{nl}    {config}{nl}  ]{nl}")));
    }
    let mut result = input.to_owned();
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, text) in edits { result.replace_range(span, &text); }
    // Verify the edited source before replacing a user's existing configuration.
    let (tokens, comments) = lex(&result)?;
    validate(&result, &tokens, &comments)?;
    Ok(result)
}
