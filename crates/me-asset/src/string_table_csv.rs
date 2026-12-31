use super::{LocalizationImportError, StringTableAsset, StringTableEntry, normalize_locale_tag};
use std::{collections::{BTreeMap, BTreeSet}, iter::Peekable, path::Path, str::Chars};

impl StringTableAsset {
    pub fn export_csv<'a>(&self, locales: impl IntoIterator<Item = &'a str>) -> Result<String, String> {
        let table = self.clone().normalized().map_err(|error| error.to_string())?;
        let mut tags = locales.into_iter().map(normalize_locale_tag).collect::<Result<BTreeSet<_>, _>>()?;
        tags.extend(table.entries.iter().flat_map(|entry| entry.translations.keys().cloned()));
        let mut csv = String::from("\u{feff}entry_id,key,comment");
        for tag in &tags {
            csv.push(',');
            csv.push_str(tag);
        }
        csv.push_str("\r\n");
        for entry in &table.entries {
            csv.push_str(&entry.entry_id.to_string());
            csv.push(',');
            write_field(&mut csv, &entry.key);
            csv.push(',');
            write_field(&mut csv, &entry.comment);
            for tag in &tags {
                csv.push(',');
                // An unquoted empty field omits a translation. A quoted empty field preserves an authored empty value.
                if let Some(value) = entry.translations.get(tag) { write_field(&mut csv, value); }
            }
            csv.push_str("\r\n");
        }
        Ok(csv)
    }

    pub fn save_csv<'a>(&self, path: &Path, locales: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
        let csv = self.export_csv(locales)?;
        crate::file::atomic_write(path, csv.as_bytes()).map_err(|error| error.to_string())
    }

    /// Merge CSV entries by stable ID, or by key when the ID is empty.
    pub fn import_csv(&self, bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|error| format!("CSV must use UTF-8 (byte {}).", error.valid_up_to() + 1))?;
        let mut records = Records { chars: text.strip_prefix('\u{feff}').unwrap_or(text).chars().peekable(), line: 1 };
        let (header_line, header) = records.read()?.ok_or("CSV header is missing.")?;
        let mut columns = BTreeMap::new();
        for (index, field) in header.iter().enumerate() {
            let name = match field.value.as_str() {
                name @ ("entry_id" | "key" | "comment") => name.to_owned(),
                locale => normalize_locale_tag(locale).map_err(|error| at(header_line, error))?,
            };
            if columns.insert(name.clone(), index).is_some() { return Err(at(header_line, format!("Duplicate column {name}."))); }
        }
        let (&id_column, &key_column) = columns.get("entry_id").zip(columns.get("key")).ok_or_else(|| at(header_line, "Expected entry_id and key columns."))?;
        let comment_column = columns.remove("comment");
        columns.remove("entry_id");
        columns.remove("key");

        let mut table = self.clone().normalized().map_err(|error| format!("Fix the current draft before importing CSV. {error}"))?;
        let by_id: BTreeMap<_, _> = table.entries.iter().enumerate().map(|(index, entry)| (entry.entry_id, index)).collect();
        let by_key: BTreeMap<_, _> = table.entries.iter().map(|entry| (entry.key.as_str(), entry.entry_id)).collect();
        let mut ids = BTreeMap::new();
        let mut keys = BTreeMap::new();
        let mut rows = Vec::new();
        while let Some((line, mut fields)) = records.read()? {
            if fields.len() != header.len() { return Err(at(line, format!("Expected {} fields, found {}.", header.len(), fields.len()))); }
            let key = std::mem::take(&mut fields[key_column].value);
            if let Some(first) = keys.insert(key.clone(), line) { return Err(at(line, format!("Duplicate key {key:?} (first used on line {first})."))); }
            let known_id = by_key.get(key.as_str()).copied();
            let id = match fields[id_column].value.trim() {
                "" => known_id,
                value => {
                    let id = value.parse::<u64>().ok().filter(|id| *id > 0 && *id < u64::MAX).ok_or_else(|| at(line, format!("Invalid entry_id {value:?}.")))?;
                    if id < table.next_entry_id && !by_id.contains_key(&id) { return Err(at(line, format!("Entry #{id} has been retired. Leave entry_id empty for a new entry."))); }
                    Some(id)
                }
            };
            if let Some(id) = id && let Some(first) = ids.insert(id, line) { return Err(at(line, format!("Duplicate entry_id {id} (first used on line {first})."))); }
            rows.push((line, fields, id, key));
        }

        let mut next = table.next_entry_id;
        for (line, mut fields, id, key) in rows {
            let id = if let Some(id) = id { id } else {
                while ids.contains_key(&next) { next += 1; }
                let id = next;
                next = next.checked_add(1).ok_or_else(|| at(line, "No more entry IDs are available."))?;
                id
            };
            let mut entry = by_id.get(&id).map_or_else(|| StringTableEntry { entry_id: id, key: String::new(), translations: BTreeMap::new(), plural_translations: BTreeMap::new(), comment: String::new() }, |&index| table.entries[index].clone());
            entry.key = key;
            if let Some(column) = comment_column { entry.comment = std::mem::take(&mut fields[column].value); }
            for (tag, &column) in &columns {
                let Field { value, quoted } = std::mem::take(&mut fields[column]);
                if value.is_empty() && !quoted { entry.translations.remove(tag); }
                else { entry.translations.insert(tag.clone(), value); }
            }
            if let Some(&index) = by_id.get(&id) { table.entries[index] = entry; }
            else { table.entries.push(entry); }
            table.next_entry_id = table.next_entry_id.max(id + 1);
        }
        table.normalized().map_err(|error| match &error {
            LocalizationImportError::InvalidEntryKey(key) | LocalizationImportError::DuplicateEntryKey(key)
            | LocalizationImportError::MalformedPlaceholderSyntax { key, .. } => keys.get(key).map_or_else(|| error.to_string(), |line| at(*line, &error)),
            _ => error.to_string(),
        })
    }
}

#[cfg(test)]
#[path = "string_table_csv_tests.rs"]
mod tests;

fn at(line: usize, message: impl std::fmt::Display) -> String { format!("CSV line {line}: {message}") }

fn write_field(csv: &mut String, field: &str) {
    if !field.is_empty() && !field.contains([',', '"', '\r', '\n']) {
        csv.push_str(field);
        return;
    }
    csv.push('"');
    for ch in field.chars() {
        if ch == '"' { csv.push('"'); }
        csv.push(ch);
    }
    csv.push('"');
}

#[derive(Default)]
struct Field { value: String, quoted: bool }

#[derive(PartialEq, Eq)]
enum State { Start, Unquoted, Quoted, Closed }

struct Records<'a> { chars: Peekable<Chars<'a>>, line: usize }

impl Records<'_> {
    fn read(&mut self) -> Result<Option<(usize, Vec<Field>)>, String> {
        use State::*;
        while self.chars.peek().is_some() {
            let start = self.line;
            let mut state = Start;
            let mut fields = Vec::new();
            let mut value = String::new();
            while let Some(ch) = self.chars.next() {
                match (state, ch) {
                    (Start, '"') => state = Quoted,
                    (Quoted, '"') => {
                        if self.chars.next_if_eq(&'"').is_some() { value.push('"'); state = Quoted; }
                        else { state = Closed; }
                    }
                    (current, '\r' | '\n') => {
                        let crlf = ch == '\r' && self.chars.next_if_eq(&'\n').is_some();
                        self.line += 1;
                        if current != Quoted { state = current; break; }
                        value.push(ch);
                        if crlf { value.push('\n'); }
                        state = Quoted;
                    }
                    (Quoted, ch) => { value.push(ch); state = Quoted; }
                    (current, ',') => { fields.push(Field { value: std::mem::take(&mut value), quoted: current == Closed }); state = Start; }
                    (Closed, _) => return Err(at(self.line, "Expected a comma or line break after a closing quote.")),
                    (Unquoted, '"') => return Err(at(self.line, "Unexpected quote in an unquoted field.")),
                    (_, ch) => { value.push(ch); state = Unquoted; }
                }
            }
            if state == Quoted { return Err(at(start, "Unclosed quoted field.")); }
            if fields.is_empty() && state == Start { continue; }
            fields.push(Field { value, quoted: state == Closed });
            return Ok(Some((start, fields)));
        }
        Ok(None)
    }
}
