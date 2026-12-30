use super::lex::word_prefix;
use std::{collections::{BTreeMap, BTreeSet}, sync::OnceLock};

#[derive(Clone)]
pub(super) struct Member {
    pub label: String,
    pub detail: String,
    pub child: String,
    pub call: Option<String>,
}

impl Member {
    pub fn return_type(&self) -> Option<&str> {
        let signature = self.detail[self.label.len()..].trim_start_matches('?').trim_start();
        let parameters = after_type_arguments(signature)?.trim_start();
        let (_, end) = parameter_range(parameters)?;
        let name = word_prefix(parameters[end + 1..].trim_start().strip_prefix(':')?.trim_start());
        (!name.is_empty()).then_some(name)
    }
}

#[derive(Default)]
pub(super) struct Sdk {
    pub globals: Vec<Member>,
    pub types: Vec<String>,
    sections: BTreeMap<String, Vec<Member>>,
    constructors: BTreeMap<String, Member>,
    parents: BTreeMap<String, Vec<String>>,
}

impl Sdk {
    pub fn current() -> &'static Self {
        static SDK: OnceLock<Sdk> = OnceLock::new();
        SDK.get_or_init(|| Self::parse(me_scene::project_scripts::declarations()))
    }

    pub fn members<'a>(&'a self, section: &'a str) -> impl Iterator<Item = &'a Member> {
        let mut pending = vec![section];
        let mut visited = BTreeSet::new();
        std::iter::from_fn(move || {
            while let Some(section) = pending.pop() {
                if !visited.insert(section) { continue; }
                if let Some(parents) = self.parents.get(section) { pending.extend(parents.iter().rev().map(String::as_str)); }
                if let Some(members) = self.sections.get(section) { return Some(members); }
            }
            None
        }).flatten()
    }

    pub fn constructor(&self, name: &str) -> Option<&Member> { self.constructors.get(name) }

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
            if let Some((name, declaration, alias, exported)) = declaration(text) {
                if exported && !sdk.types.iter().any(|known| known == name) { sdk.types.push(name.to_owned()); }
                let declaration = after_type_arguments(declaration.trim_start()).unwrap_or("").trim_start();
                let parents = if alias {
                    declaration.strip_prefix('=').and_then(|rhs| rhs.split_once('{')).map(|(parents, _)| parents)
                } else {
                    declaration.strip_prefix("extends ").map(|parents| parents.split('{').next().unwrap_or(parents))
                };
                if let Some(parents) = parents {
                    let mut parents = parents.trim_start();
                    while !parents.is_empty() {
                        let parent = word_prefix(parents);
                        if parent.is_empty() { break; }
                        sdk.parents.entry(name.to_owned()).or_default().push(parent.to_owned());
                        parents = after_type_arguments(parents[parent.len()..].trim_start()).unwrap_or("").trim_start();
                        let Some(tail) = parents.strip_prefix([',', '&']) else { break; };
                        parents = tail.trim_start();
                    }
                }
                if text.ends_with('{') { sections.push((indent, name.to_owned())); }
            } else if text == "declare global {" {
                sections.push((indent, String::new()));
            } else if let Some((_, parent)) = sections.last() {
                if let Some(mut member) = parse_member(text) {
                    if member.label == "constructor" {
                        if !parent.is_empty() { sdk.constructors.insert(parent.clone(), member); }
                    } else if parent.is_empty() {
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

fn declaration(text: &str) -> Option<(&str, &str, bool, bool)> {
    let exported = text.starts_with("export ");
    let text = text.strip_prefix("export ").unwrap_or(text);
    let text = text.strip_prefix("declare ").unwrap_or(text);
    let alias = text.starts_with("type ");
    let rest = ["interface ", "abstract class ", "class ", "type "].into_iter().find_map(|prefix| text.strip_prefix(prefix))?;
    let name = word_prefix(rest);
    (!name.is_empty()).then_some((name, &rest[name.len()..], alias, exported))
}

fn parse_member(text: &str) -> Option<Member> {
    if ["static ", "private ", "protected "].into_iter().any(|prefix| text.starts_with(prefix)) { return None; }
    let text = text.strip_prefix("public ").unwrap_or(text);
    let text = text.strip_prefix("abstract ").unwrap_or(text);
    let text = text.strip_prefix("readonly ").or_else(|| text.strip_prefix("const ")).unwrap_or(text);
    let label = word_prefix(text);
    if label.is_empty() { return None; }
    let suffix = text[label.len()..].trim_start_matches('?').trim_start();
    let (child, call) = if let Some(ty) = suffix.strip_prefix(':') {
        (word_prefix(ty.trim_start().trim_start_matches("Readonly<")).to_owned(), None)
    } else if suffix.starts_with(['(', '<']) {
        let parameters = after_type_arguments(suffix)?.trim_start();
        let (begin, end) = parameter_range(parameters)?;
        (String::new(), Some(parameters[begin..end].to_owned()))
    } else { return None; };
    Some(Member { label: label.to_owned(), detail: text.trim_end_matches(';').to_owned(), child, call })
}

pub(super) fn after_type_arguments(text: &str) -> Option<&str> {
    if !text.starts_with('<') { return Some(text); }
    let (mut depth, mut quote, mut escaped, mut previous) = (0, None, false, '\0');
    for (i, ch) in text.char_indices() {
        if let Some(delimiter) = quote {
            if !escaped && ch == delimiter { quote = None; }
            escaped = !escaped && ch == '\\';
        } else {
            match ch {
                '\'' | '"' | '\u{60}' => quote = Some(ch),
                '<' => depth += 1,
                '>' if previous != '=' => {
                    depth -= 1;
                    if depth == 0 { return Some(&text[i + 1..]); }
                }
                _ => {}
            }
        }
        previous = ch;
    }
    None
}

// Hook parameters and method signatures can contain function types and tuple commas.
fn parameter_range(suffix: &str) -> Option<(usize, usize)> {
    let begin = suffix.starts_with('(').then_some(1)?;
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

#[cfg(test)]
#[test]
fn completion_indexes_the_same_reflected_types_as_new_projects() {
    let sdk = Sdk::current();
    for name in ["LocalTransform", "Light2D", "SpriteRenderer", "NavAgent3D", "RigidBody3D"] {
        assert!(sdk.types.iter().any(|ty| ty == name), "{name}");
    }
    assert!(sdk.members("Behaviour").any(|member| member.label == "getComponent"));
    assert!(sdk.members("CharacterController3D").any(|member| member.label == "move"));
}

#[cfg(test)]
#[test]
fn completion_sdk_components_indexes_merged_and_generic_declarations() {
    let sdk = Sdk::parse(r#"
export declare abstract class Base {
  private constructor();
  static hidden: number;
  readonly position: Point;
  abstract visit<T extends (item: [number, string]) => unknown>(visitor: T): void;
}
interface Hooks {
  onUpdate?(ctx: Context): void;
}
export declare class Child extends Base {
  constructor(source: string | Ref, capacity: number);
}
export interface Child extends Hooks {}
export type Old<T extends Record<string, string>> = Hooks & {
  fields?: T;
};
"#);
    assert_eq!(sdk.types, ["Base", "Child", "Old"]);
    assert_eq!(sdk.constructor("Child").unwrap().call.as_deref(), Some("source: string | Ref, capacity: number"));
    let child: Vec<_> = sdk.members("Child").map(|member| (member.label.as_str(), member.call.as_deref())).collect();
    assert_eq!(child, [("position", None), ("visit", Some("visitor: T")), ("onUpdate", Some("ctx: Context"))]);
    assert_eq!(sdk.members("Old").map(|member| member.label.as_str()).collect::<Vec<_>>(), ["fields", "onUpdate"]);
}
