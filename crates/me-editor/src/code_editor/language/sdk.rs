use super::lex::word_prefix;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone)]
pub(super) struct Member {
    pub label: String,
    pub detail: String,
    pub child: String,
    pub call: Option<String>,
}

#[derive(Default)]
pub(super) struct Sdk {
    pub globals: Vec<Member>,
    pub types: Vec<String>,
    sections: BTreeMap<String, Vec<Member>>,
    parents: BTreeMap<String, String>,
}

impl Sdk {
    pub fn current() -> &'static Self {
        static SDK: OnceLock<Sdk> = OnceLock::new();
        SDK.get_or_init(|| Self::parse(&me_script::generate_sdk_dts(&me_base::TypeRegistry::default())))
    }

    pub fn members(&self, section: &str) -> impl Iterator<Item = &Member> {
        self.sections.get(section).into_iter().flatten().chain(
            self.parents.get(section).and_then(|parent| self.sections.get(parent)).into_iter().flatten(),
        )
    }

    pub fn namespace(&self, chain: &[&str], local: impl FnOnce(&str) -> Option<String>) -> Option<String> {
        let (first, parts) = chain.split_first()?;
        let mut section = local(first).or_else(|| self.globals.iter().find(|global| global.label == *first).map(|global| global.child.clone()))?;
        for part in parts {
            let next = self.members(&section).find(|m| m.label == *part && !m.child.is_empty())?.child.clone();
            section = next;
        }
        Some(section)
    }

    fn parse(dts: &str) -> Self {
        let mut sdk = Self::default();
        let mut sections: Vec<(usize, String)> = Vec::new();
        let mut in_doc = false;
        for line in dts.lines() {
            let text = line.trim();
            if in_doc || text.starts_with("/*") {
                in_doc = !text.contains("*/");
                continue;
            }
            if text.is_empty() || text.starts_with("//") { continue; }
            let indent = line.len() - line.trim_start().len();
            while sections.last().is_some_and(|(level, _)| *level >= indent) { sections.pop(); }
            if let Some(rest) = text.strip_prefix("export interface ") {
                let name = word_prefix(rest);
                sdk.types.push(name.to_owned());
                if let Some(parent) = rest[name.len()..].trim_start().strip_prefix("extends ") {
                    sdk.parents.insert(name.to_owned(), word_prefix(parent).to_owned());
                }
                sections.push((indent, name.to_owned()));
            } else if let Some(rest) = text.strip_prefix("export type ") {
                let name = word_prefix(rest);
                sdk.types.push(name.to_owned());
                if name == "BehaviourModule" { sections.push((indent, name.to_owned())); }
            } else if text == "declare global {" {
                sections.push((indent, String::new()));
            } else if let Some((_, parent)) = sections.last() {
                if let Some(mut member) = parse_member(text) {
                    if parent.is_empty() {
                        sdk.globals.push(member);
                    } else {
                        let nested = member.call.is_none() && member.child.is_empty() && (text.ends_with('{') || text.contains("<{"));
                        if nested { member.child = format!("{parent}.{}", member.label); }
                        let path = member.child.clone();
                        sdk.sections.entry(parent.clone()).or_default().push(member);
                        if nested {
                            if text.ends_with('{') { sections.push((indent, path)); }
                            else if let Some(body) = text.split_once("<{").and_then(|(_, body)| body.split_once("}>")).map(|(body, _)| body) {
                                sdk.sections.entry(path).or_default().extend(body.split(';').filter_map(|part| parse_member(part.trim())));
                            }
                        }
                    }
                }
            }
        }
        sdk
    }
}

fn parse_member(text: &str) -> Option<Member> {
    let text = text.strip_prefix("readonly ").or_else(|| text.strip_prefix("const ")).unwrap_or(text);
    let label = word_prefix(text);
    if label.is_empty() { return None; }
    let suffix = text[label.len()..].trim_start_matches('?').trim_start();
    let (child, call) = if let Some(ty) = suffix.strip_prefix(':') {
        (word_prefix(ty.trim_start().trim_start_matches("Readonly<")).to_owned(), None)
    } else if suffix.starts_with(['(', '<']) {
        let (begin, end) = parameter_range(suffix)?;
        (String::new(), Some(suffix[begin..end].to_owned()))
    } else { return None; };
    Some(Member { label: label.to_owned(), detail: text.trim_end_matches(';').to_owned(), child, call })
}

// Hook parameters and method signatures can contain function types and tuple commas.
fn parameter_range(suffix: &str) -> Option<(usize, usize)> {
    let begin = suffix.find('(')? + 1;
    let mut nested = 0;
    for (i, ch) in suffix[begin..].char_indices() {
        match ch {
            '(' => nested += 1,
            ')' if nested == 0 => return Some((begin, begin + i)),
            ')' => nested -= 1,
            _ => {}
        }
    }
    None
}
