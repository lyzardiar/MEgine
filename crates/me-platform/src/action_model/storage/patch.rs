//! Patch borrowed RON values, never text matches. Fields outside the model are opaque.
use super::*;
use ron::value::RawValue;
use std::ops::Range;

type Raw<'a> = &'a RawValue;

fn present<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Raw<'de>>, D::Error> {
    <&RawValue>::deserialize(de).map(Some)
}

#[derive(Deserialize)]
#[serde(rename = "InputActionAsset")]
struct Asset<'a> {
    #[serde(borrow)]
    maps: Raw<'a>,
}

#[derive(Deserialize)]
#[serde(rename = "ActionMapDef")]
struct Map<'a> {
    #[serde(borrow)]
    name: Raw<'a>,
    #[serde(default, borrow, deserialize_with = "present")]
    default_enabled: Option<Raw<'a>>,
    #[serde(borrow)]
    actions: Raw<'a>,
}

#[derive(Deserialize)]
#[serde(rename = "ActionDef")]
struct Action<'a> {
    #[serde(borrow)]
    name: Raw<'a>,
    #[serde(borrow)]
    bindings: [Raw<'a>; SLOTS_PER_ACTION],
}

#[derive(Deserialize)]
#[serde(rename = "InputBinding")]
struct Binding<'a> {
    #[serde(borrow)]
    trigger: Raw<'a>,
    #[serde(default, borrow, deserialize_with = "present")]
    modifiers: Option<Raw<'a>>,
}

#[derive(Deserialize)]
#[serde(rename = "ModifierMask")]
struct Mask<'a> {
    #[serde(default, borrow, deserialize_with = "present")]
    ctrl: Option<Raw<'a>>,
    #[serde(default, borrow, deserialize_with = "present")]
    shift: Option<Raw<'a>>,
    #[serde(default, borrow, deserialize_with = "present")]
    alt: Option<Raw<'a>>,
}

#[derive(Deserialize)]
enum Trigger<'a> {
    Key(#[serde(borrow)] Raw<'a>),
    Mouse(#[serde(borrow)] Raw<'a>),
    Unbound,
}

struct Edits<'a> {
    source: &'a str,
    edits: Vec<(Range<usize>, String)>,
}

pub(super) fn encode(source: &str, target: &InputActionAsset) -> Option<Vec<u8>> {
    let mut old: InputActionAsset = ron::from_str(source).ok()?;
    old.validate().ok()?;
    if &old == target { return Some(source.as_bytes().to_vec()); }
    let raw: Asset = ron::from_str(source).ok()?;
    let mut edits = Edits { source, edits: Vec::new() };
    edits.rows(raw.maps, &old.maps, &target.maps, |m| &m.name, Edits::map)?;
    edits.edits.sort_by_key(|(range, _)| range.start);
    let mut text = String::new();
    let mut cursor = 0;
    for (range, replacement) in edits.edits {
        text.push_str(source.get(cursor..range.start)?);
        text.push_str(&replacement);
        cursor = range.end;
    }
    text.push_str(source.get(cursor..)?);
    // A hidden duplicate binding can become live after another row changes. Fail
    // closed if loading the proposed file would yield anything but the draft.
    let mut check: InputActionAsset = ron::from_str(&text).ok()?;
    check.validate().ok()?;
    (&check == target).then(|| text.into_bytes())
}

impl Edits<'_> {
    fn span(&self, value: Raw<'_>) -> Option<Range<usize>> {
        let slice = value.trim().get_ron();
        let start = (slice.as_ptr() as usize).checked_sub(self.source.as_ptr() as usize)?;
        let end = start.checked_add(slice.len())?;
        (self.source.get(start..end)? == slice).then_some(start..end)
    }

    fn replace(&mut self, value: Raw<'_>, new: &impl Serialize) -> Option<()> {
        let span = self.span(value)?;
        if self.source[span.clone()].contains('/') { return None; } // Embedded comment.
        self.edits.push((span, ron::to_string(new).ok()?));
        Some(())
    }

    fn field(&mut self, owner: Raw<'_>, name: &str, field: Option<Raw<'_>>, new: &impl Serialize) -> Option<()> {
        if let Some(value) = field { return self.replace(value, new); }
        // Put omitted defaults first. This also works for an empty mask and
        // keeps any trailing commas and end-of-line comments undisturbed.
        let span = self.span(owner)?;
        let prefix = self.source[span.clone()].split_once('(')?.0;
        if prefix.contains('/') { return None; }
        let at = span.start + prefix.len() + 1;
        self.edits.push((at..at, format!("{name}: {}, ", ron::to_string(new).ok()?)));
        Some(())
    }

    fn map(&mut self, row: Raw<'_>, old: &ActionMapDef, new: &ActionMapDef) -> Option<()> {
        let map: Map = row.into_rust().ok()?;
        if old.name != new.name { self.replace(map.name, &new.name)?; }
        if old.default_enabled != new.default_enabled {
            self.field(row, "default_enabled", map.default_enabled, &new.default_enabled)?;
        }
        self.rows(map.actions, &old.actions, &new.actions, |a| &a.name, Edits::action)
    }

    fn action(&mut self, row: Raw<'_>, old: &ActionDef, new: &ActionDef) -> Option<()> {
        let action: Action = row.into_rust().ok()?;
        if old.name != new.name { self.replace(action.name, &new.name)?; }
        for ((raw, before), after) in action.bindings.into_iter().zip(old.bindings).zip(new.bindings) {
            if before == after { continue; }
            let binding: Binding = raw.into_rust().ok()?;
            if before.trigger != after.trigger {
                match (binding.trigger.into_rust::<Trigger>().ok(), after.trigger) {
                    (Some(Trigger::Key(value)), InputTrigger::Key(key)) => self.replace(value, &key)?,
                    (Some(Trigger::Mouse(value)), InputTrigger::Mouse(button)) => self.replace(value, &button)?,
                    _ => self.replace(binding.trigger, &after.trigger)?,
                }
            }
            // Compare the actual mask, including any modifier suppressed by the old trigger.
            let mask = raw.into_rust::<InputBinding>().ok()?.modifiers;
            if mask == after.modifiers { continue; }
            let Some(owner) = binding.modifiers else {
                self.field(raw, "modifiers", None, &after.modifiers)?;
                continue;
            };
            let fields: Mask = owner.into_rust().ok()?;
            for (name, value, was, now) in [
                ("ctrl", fields.ctrl, mask.ctrl, after.modifiers.ctrl),
                ("shift", fields.shift, mask.shift, after.modifiers.shift),
                ("alt", fields.alt, mask.alt, after.modifiers.alt),
            ] {
                if was != now { self.field(owner, name, value, &now)?; }
            }
        }
        Some(())
    }

    fn rows<T: Serialize + Eq>(
        &mut self, list: Raw<'_>, old: &[T], new: &[T], name: fn(&T) -> &str,
        edit: fn(&mut Self, Raw<'_>, &T, &T) -> Option<()>,
    ) -> Option<()> {
        if old == new { return Some(()); }
        let rows: Vec<Raw> = list.into_rust().ok()?;
        if rows.len() != old.len() { return None; }
        // Maps/actions are appended by the panel. A shifted surviving name
        // signals deletion or reordering, not a rename at the same index.
        let names: HashSet<_> = old.iter().map(name).collect();
        let shifted = new.iter().enumerate().any(|(i, item)| {
            names.contains(name(item)) && old.get(i).map(name) != Some(name(item))
        });
        if new.len() < old.len() || shifted {
            let raw = list.trim().get_ron();
            if raw.contains('/') || !plain_rows(raw) { return None; }
            return self.replace(list, &new);
        }
        for ((raw, before), after) in rows.iter().zip(old).zip(new) {
            if before != after { edit(self, raw, before, after)?; }
        }
        if old.len() < new.len() {
            let mut extra = ron::to_string(&new[old.len()..]).ok()?;
            extra.pop()?;
            extra.remove(0);
            let at = if let Some(last) = rows.last() {
                extra.insert_str(0, ", ");
                self.span(last)?.end
            } else {
                self.span(list)?.start + 1
            };
            self.edits.push((at..at, extra));
        }
        Some(())
    }
}

// Only allow whole-list replacements when *all* fields are understood, at
// every level. Checking the typed model alone silently accepts extension data.
#[allow(dead_code)]
fn plain_rows(text: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename = "ActionMapDef")]
    struct PlainMap { name: String, #[serde(default)] default_enabled: bool, actions: Vec<PlainAction> }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename = "ActionDef")]
    struct PlainAction { name: String, bindings: [PlainBinding; SLOTS_PER_ACTION] }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename = "InputBinding")]
    struct PlainBinding { trigger: InputTrigger, #[serde(default)] modifiers: PlainMask }
    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields, rename = "ModifierMask")]
    struct PlainMask { #[serde(default)] ctrl: bool, #[serde(default)] shift: bool, #[serde(default)] alt: bool }

    ron::from_str::<Vec<PlainMap>>(text).is_ok() || ron::from_str::<Vec<PlainAction>>(text).is_ok()
}
