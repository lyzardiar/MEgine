use super::super::{Table, params};
use me_project::localization_settings::normalize_locale_tag;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{HashMap, HashSet};

pub(super) const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_UNITS: usize = 10_000;
const MAX_TEXT: usize = 256 * 1024;
const NS: &str = "urn:oasis:names:tc:xliff:document:1.2";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

fn encoded(text: &str) -> Result<String, String> {
    if text.len() > MAX_TEXT { return Err(format!("XLIFF text exceeds {MAX_TEXT} bytes.")); }
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\r' => escaped.push_str("&#13;"),
            '\n' => escaped.push_str("&#10;"),
            '\t' => escaped.push_str("&#9;"),
            '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}' => escaped.push(character),
            _ => return Err(format!("XLIFF cannot represent U+{:04X}.", character as u32)),
        }
    }
    Ok(escaped)
}

pub(super) fn export(table: &Table, original: &str, source: &str, target: &str) -> Result<String, String> {
    let table = table.clone().normalized().map_err(|error| error.to_string())?;
    let (source, target) = languages(source, target)?;
    let original = encoded(original)?;
    let name = encoded(&table.table_name)?;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"{NS}\">\n  <file original=\"{original}\" product-name=\"{name}\" source-language=\"{source}\" target-language=\"{target}\" datatype=\"plaintext\">\n    <body>\n"
    );
    let mut units = 0;
    for entry in &table.entries {
        let Some(text) = entry.translations.get(&source) else { continue; };
        units += 1;
        if units > MAX_UNITS { return Err(format!("XLIFF exceeds {MAX_UNITS} translation units.")); }
        let key = encoded(&entry.key)?;
        let id = entry.entry_id;
        let source_text = encoded(text)?;
        out.push_str(&format!("      <trans-unit id=\"{id}\" resname=\"{key}\" xml:space=\"preserve\">\n        <source>{source_text}</source>\n"));
        if let Some(value) = entry.translations.get(&target) {
            validate_target(text, value, &entry.key)?;
            out.push_str(&format!("        <target>{}</target>\n", encoded(value)?));
        }
        if !entry.comment.is_empty() { out.push_str(&format!("        <note>{}</note>\n", encoded(&entry.comment)?)); }
        out.push_str("      </trans-unit>\n");
        if out.len() > MAX_BYTES { return Err(format!("XLIFF exceeds {MAX_BYTES} bytes.")); }
    }
    if units == 0 { return Err(format!("No entries have a source value in {source}.")); }
    out.push_str("    </body>\n  </file>\n</xliff>\n");
    if out.len() > MAX_BYTES { return Err(format!("XLIFF exceeds {MAX_BYTES} bytes.")); }
    Ok(out)
}

fn languages(source: &str, target: &str) -> Result<(String, String), String> {
    let source = normalize_locale_tag(source)?;
    let target = normalize_locale_tag(target)?;
    if source == target { return Err("XLIFF requires different source and target languages.".into()); }
    Ok((source, target))
}

fn validate_target(source: &str, target: &str, key: &str) -> Result<(), String> {
    let source = params(source).map_err(|offset| format!("XLIFF {key}: malformed source placeholder at byte {offset}."))?;
    if target.is_empty() { return Ok(()); }
    let target = params(target).map_err(|offset| format!("XLIFF {key}: malformed target placeholder at byte {offset}."))?;
    if source != target { return Err(format!("XLIFF {key}: target placeholders differ from the source.")); }
    Ok(())
}

fn plain_text(node: Node<'_, '_>) -> Result<String, String> {
    let mut text = String::new();
    for part in node.children() {
        if !part.is_text() { return Err(format!("XLIFF <{}> requires plain text.", node.tag_name().name())); }
        text.push_str(part.text().unwrap_or_default());
        if text.len() > MAX_TEXT { return Err(format!("XLIFF text exceeds {MAX_TEXT} bytes.")); }
    }
    Ok(text)
}

fn container(node: Node<'_, '_>) -> Result<(), String> {
    if node.children().any(|child| !child.is_element() && !child.is_comment()
        && !child.text().is_some_and(|text| text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))))
    {
        return Err(format!("Unexpected content in XLIFF <{}>.", node.tag_name().name()));
    }
    Ok(())
}

fn segment(node: Node<'_, '_>, expected: &str) -> Result<String, String> {
    if let Some(language) = node.attribute((XML_NS, "lang")) && normalize_locale_tag(language)? != expected {
        return Err(format!("XLIFF <{}> language does not match {expected}.", node.tag_name().name()));
    }
    plain_text(node)
}

fn single_child<'a, 'input>(parent: Node<'a, 'input>, ns: Option<&str>, expected: &str) -> Result<Node<'a, 'input>, String> {
    container(parent)?;
    let mut elements = parent.children().filter(Node::is_element);
    let first = elements.next().ok_or_else(|| format!("Missing XLIFF <{expected}>."))?;
    if first.tag_name().namespace() != ns || first.tag_name().name() != expected || elements.next().is_some() {
        return Err(format!("XLIFF <{}> requires exactly one <{expected}>.", parent.tag_name().name()));
    }
    Ok(first)
}

fn translation_body<'a, 'input>(file: Node<'a, 'input>, ns: Option<&str>) -> Result<Node<'a, 'input>, String> {
    container(file)?;
    let mut elements = file.children().filter(Node::is_element);
    let mut body = elements.next();
    if let Some(header) = body && header.tag_name().namespace() == ns && header.tag_name().name() == "header" {
        if header.descendants().any(|node| node.tag_name().namespace() == ns && node.tag_name().name() == "trans-unit") { return Err("XLIFF translation units must appear in the body.".into()); }
        body = elements.next();
    }
    let body = body.ok_or("Missing XLIFF <body>.")?;
    if body.tag_name().namespace() != ns || body.tag_name().name() != "body" || elements.next().is_some() { return Err("XLIFF <file> requires exactly one <body> after an optional <header>.".into()); }
    Ok(body)
}

pub(super) fn import(table: &Table, bytes: &[u8], original: &str, source: &str, target: &str) -> Result<Table, String> {
    if bytes.len() > MAX_BYTES { return Err(format!("XLIFF exceeds {MAX_BYTES} bytes.")); }
    let (source, target) = languages(source, target)?;
    let xml = std::str::from_utf8(bytes).map_err(|error| format!("XLIFF requires UTF-8: {error}"))?;
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let options = ParsingOptions { allow_dtd: false, nodes_limit: 120_000 };
    let document = Document::parse_with_options(xml, options).map_err(|error| format!("Invalid XLIFF XML: {error}"))?;
    let root = document.root_element();
    let ns = root.tag_name().namespace();
    if root.tag_name().name() != "xliff" || !matches!(ns, Some(NS) | None) || root.attribute("version") != Some("1.2") {
        return Err("Expected XLIFF 1.2.".into());
    }
    let file = single_child(root, ns, "file")?;
    if file.attribute("original") != Some(original) { return Err("XLIFF belongs to a different String Table.".into()); }
    if file.attribute("datatype") != Some("plaintext") { return Err("XLIFF requires plaintext data.".into()); }
    let file_languages = languages(file.attribute("source-language").unwrap_or_default(), file.attribute("target-language").unwrap_or_default())?;
    if file_languages != (source.clone(), target.clone()) { return Err(format!("XLIFF requires the selected language pair {source} → {target}.")); }
    let body = translation_body(file, ns)?;
    container(body)?;
    let by_id: HashMap<_, _> = table.entries.iter().enumerate().map(|(index, entry)| (entry.entry_id, index)).collect();
    let by_key: HashMap<_, _> = table.entries.iter().enumerate().map(|(index, entry)| (entry.key.as_str(), index)).collect();
    if by_id.len() != table.entries.len() || by_key.len() != table.entries.len() { return Err("String Table has duplicate entry identities.".into()); }
    let mut ids = HashSet::new();
    let mut entries = HashSet::new();
    let mut updates = Vec::new();
    for unit in body.children().filter(Node::is_element) {
        if ids.len() == MAX_UNITS { return Err(format!("XLIFF exceeds {MAX_UNITS} translation units.")); }
        if unit.tag_name().namespace() != ns || unit.tag_name().name() != "trans-unit" { return Err("XLIFF body supports only plain translation units.".into()); }
        let id = unit.attribute("id").filter(|id| !id.is_empty()).ok_or("XLIFF translation unit is missing its id.")?;
        if !ids.insert(id) { return Err(format!("Duplicate XLIFF unit id {id}.")); }
        let key = unit.attribute("resname");
        let index = if id.bytes().all(|byte| byte.is_ascii_digit()) {
            id.parse::<u64>().ok().and_then(|id| by_id.get(&id)).copied()
        } else { key.and_then(|key| by_key.get(key)).copied() }
        .ok_or_else(|| format!("Unknown XLIFF entry {id}."))?;
        let entry = &table.entries[index];
        if key.is_some_and(|key| key != entry.key) { return Err(format!("XLIFF unit {id} has a mismatched resname.")); }
        if !entries.insert(index) { return Err(format!("Duplicate XLIFF entry {}.", entry.key)); }
        container(unit)?;
        let mut source_text = None;
        let mut target_text = None;
        for child in unit.children().filter(Node::is_element) {
            if child.tag_name().namespace() != ns { return Err(format!("Unsupported markup in XLIFF unit {id}.")); }
            match child.tag_name().name() {
                "source" if source_text.is_none() => source_text = Some(segment(child, &source)?),
                "target" if target_text.is_none() => target_text = Some(segment(child, &target)?),
                "note" => { plain_text(child)?; }
                _ => return Err(format!("Unexpected or repeated XLIFF element in unit {id}.")),
            }
        }
        let expected = entry.translations.get(&source).ok_or_else(|| format!("XLIFF {} has no existing {source} source.", entry.key))?;
        if source_text.as_ref() != Some(expected) { return Err(format!("XLIFF {} source differs from the current String Table.", entry.key)); }
        if let Some(value) = target_text {
            validate_target(expected, &value, &entry.key)?;
            if entry.translations.get(&target) != Some(&value) { updates.push((index, value)); }
        }
    }
    let mut imported = table.clone();
    for (index, value) in updates { imported.entries[index].translations.insert(target.clone(), value); }
    Ok(imported)
}
