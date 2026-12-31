//! Compact CLDR plural inspection, preview, and inline form editing for string table entries.

use super::{Draft, EditorState, StringTableEntry, UiNodeId, UiTree, actions, kit, params, pk, ui};
use me_asset::string_table::{PluralCategory, cldr_cardinal_category, visit_template};
use std::collections::BTreeSet;

const PREVIEW_COUNTS: [i64; 4] = [0, 1, 2, 5];

pub(super) fn plural_count(entry: &StringTableEntry, locale: &str) -> usize {
    entry.plural_translations.get(locale).map_or(0, |forms| forms.len())
}

pub(super) fn has_syntax_error(entry: &StringTableEntry) -> bool {
    entry
        .plural_translations
        .values()
        .flat_map(|forms| forms.values())
        .any(|template| params(template).is_err())
}

pub(super) fn preview_line(entry: &StringTableEntry, locale: &str) -> String {
    let forms = entry.plural_translations.get(locale);
    let fallback = entry.translations.get(locale).map(String::as_str).unwrap_or("");
    PREVIEW_COUNTS
        .iter()
        .map(|&count| {
            let category = cldr_cardinal_category(locale, count);
            let template = forms
                .and_then(|map| {
                    map.get(&category)
                        .filter(|text| !text.is_empty())
                        .or_else(|| map.get(&PluralCategory::Other).filter(|text| !text.is_empty()))
                })
                .map(String::as_str)
                .unwrap_or(fallback);
            format!("{count}: {}", render_count(template, count))
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn render_count(template: &str, count: i64) -> String {
    let out = std::cell::RefCell::new(String::with_capacity(template.len()));
    let ok = visit_template(
        template,
        |literal| out.borrow_mut().push_str(literal),
        |name| {
            let mut buf = out.borrow_mut();
            if name == "count" {
                buf.push_str(&count.to_string());
            } else {
                buf.push('{');
                buf.push_str(name);
                buf.push('}');
            }
        },
    )
    .is_ok();
    if ok { out.into_inner() } else { "<syntax error>".into() }
}

pub(super) fn render_section(
    tree: &mut UiTree,
    state: &EditorState,
    card: UiNodeId,
    entry: &StringTableEntry,
    locale: &str,
    expanded: &BTreeSet<(u64, String)>,
    editable: bool,
) {
    let id = entry.entry_id;
    let count = plural_count(entry, locale);
    let is_open = expanded.contains(&(id, locale.to_owned()));
    let label = if is_open {
        format!("▾ Plurals ({count}) · {locale}")
    } else {
        format!("▸ Plurals ({count}) · {locale}")
    };
    let toggle_row = kit::row(tree, format!("LocEntry_{id}::pluralRow_{locale}"), 21.0, 2.0, [0.0; 2]);
    tree.add_child(card, toggle_row);
    ui::button(
        tree,
        state,
        toggle_row,
        &format!("Btn_LocEntryPluralToggle_{id}_{locale}"),
        &label,
        if count > 0 { ui::CYAN } else { pk::MUTED },
        true,
    );
    if count > 0 || is_open {
        ui::label(
            tree,
            card,
            &format!("LocEntry_{id}::{locale}PluralPreview"),
            &preview_line(entry, locale),
            pk::MUTED,
        );
    }
    if !is_open {
        return;
    }
    let forms = entry.plural_translations.get(locale);
    for category in PluralCategory::ALL {
        let name = category.as_str();
        let value = forms
            .and_then(|map| map.get(&category))
            .map_or("", String::as_str);
        let invalid = !value.is_empty() && params(value).is_err();
        ui::input(
            tree,
            state,
            card,
            &format!("LocEntryPluralInput_{id}_{locale}_{name}"),
            value,
            &format!("{locale} [{name}]"),
            invalid,
            editable,
        );
    }
}

pub(super) fn apply_live_edit(state: &EditorState, entry: &mut StringTableEntry) {
    let Some((id, locale, category_name, value)) = actions::plural_field(state) else { return; };
    if id != entry.entry_id {
        return;
    }
    let Some(category) = PluralCategory::parse(category_name) else { return; };
    set_form(entry, locale, category, value);
}

pub(super) fn apply_field(id: &str, value: &str, draft: &mut Draft) -> bool {
    let Some((entry_id, locale, category)) = parse_input_id(id) else { return false; };
    draft.edit(|table| {
        if let Some(entry) = table.entries.iter_mut().find(|entry| entry.entry_id == entry_id) {
            set_form(entry, locale, category, value);
        }
    });
    true
}

pub(super) fn toggle_command(id: &str, expanded: &mut BTreeSet<(u64, String)>) -> bool {
    let Some(rest) = id.strip_prefix("Btn_LocEntryPluralToggle_") else { return false; };
    let Some((entry_str, locale)) = rest.split_once('_') else { return false; };
    let Ok(entry_id) = entry_str.parse::<u64>() else { return false; };
    let key = (entry_id, locale.to_owned());
    if !expanded.remove(&key) {
        expanded.insert(key);
    }
    true
}

pub(super) fn input_value(id: &str, draft: &Draft) -> Option<String> {
    let (entry_id, locale, category) = parse_input_id(id)?;
    let entry = draft.author.entries.iter().find(|entry| entry.entry_id == entry_id)?;
    Some(
        entry
            .plural_translations
            .get(locale)
            .and_then(|forms| forms.get(&category))
            .cloned()
            .unwrap_or_default(),
    )
}

fn parse_input_id(id: &str) -> Option<(u64, &str, PluralCategory)> {
    let rest = id.strip_prefix("LocEntryPluralInput_")?;
    let (entry_str, locale_and_cat) = rest.split_once('_')?;
    let (locale, cat_str) = locale_and_cat.rsplit_once('_')?;
    Some((entry_str.parse().ok()?, locale, PluralCategory::parse(cat_str)?))
}

fn set_form(entry: &mut StringTableEntry, locale: &str, category: PluralCategory, value: &str) {
    if value.is_empty() {
        if let Some(forms) = entry.plural_translations.get_mut(locale) {
            forms.remove(&category);
            if forms.is_empty() {
                entry.plural_translations.remove(locale);
            }
        }
    } else {
        entry
            .plural_translations
            .entry(locale.to_owned())
            .or_default()
            .insert(category, value.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{localization_table_ui::{self as tables, Inspector}, state::FocusPanel};
    use me_asset::string_table::StringTableAsset as Table;
    use std::{collections::BTreeMap, path::PathBuf};

    #[test]
    fn plural_forms_preview_edit_undo_and_survive_csv_roundtrip() {
        let mut base = Table::new("Inventory".into());
        let entry = base.add_entry().unwrap();
        entry.key = "items.coin".into();
        entry.translations.insert("en-US".into(), "{count} coins".into());
        entry.plural_translations.insert(
            "en-US".into(),
            BTreeMap::from([
                (PluralCategory::One, "{count} coin".into()),
                (PluralCategory::Other, "{count} coins".into()),
            ]),
        );
        entry.plural_translations.insert(
            "ru-RU".into(),
            BTreeMap::from([
                (PluralCategory::One, "{count} монета".into()),
                (PluralCategory::Few, "{count} монеты".into()),
                (PluralCategory::Many, "{count} монет".into()),
            ]),
        );

        assert_eq!(preview_line(&base.entries[0], "en-US"), "0: 0 coins | 1: 1 coin | 2: 2 coins | 5: 5 coins");
        assert_eq!(preview_line(&base.entries[0], "ru-RU"), "0: 0 монет | 1: 1 монета | 2: 2 монеты | 5: 5 монет");

        let asset = PathBuf::from("Inventory.loctable.ron");
        let mut state = EditorState::default();
        state.selected_asset = Some(asset.clone());
        state.focus_panel = FocusPanel::Project;
        let mut app = me_app::App::default();
        *state.localization_authoring.table.get_mut() = Inspector {
            path: asset.clone(),
            draft: Some(Draft::new(base.clone())),
            ..Default::default()
        };

        // Regular translation edit preserves plural_translations.
        tables::field("LocEntryValueInput_1_en-US", "{count} gold", &mut state);
        assert_eq!(
            state.localization_authoring.table.borrow().draft.as_ref().unwrap().author.entries[0].plural_translations,
            base.entries[0].plural_translations,
        );

        // Toggle plural editor open and edit a form.
        assert!(actions::command("Btn_LocEntryPluralToggle_1_en-US", &mut state, &mut app));
        tables::field("LocEntryPluralInput_1_en-US_zero", "no coins", &mut state);
        assert_eq!(
            preview_line(&state.localization_authoring.table.borrow().draft.as_ref().unwrap().author.entries[0], "en-US"),
            "0: 0 coins | 1: 1 coin | 2: 2 coins | 5: 5 coins",
        );
        assert_eq!(
            state.localization_authoring.table.borrow().draft.as_ref().unwrap().author.entries[0].plural_translations["en-US"][&PluralCategory::Zero],
            "no coins",
        );

        // Undo restores prior plural map, redo reapplies it.
        assert!(actions::command("LocTableUndoBtn", &mut state, &mut app));
        assert!(!state.localization_authoring.table.borrow().draft.as_ref().unwrap().author.entries[0].plural_translations["en-US"].contains_key(&PluralCategory::Zero));
        assert!(actions::command("LocTableRedoBtn", &mut state, &mut app));

        // CSV merge preserves plural_translations on matching entry.
        let edited = state.localization_authoring.table.borrow().draft.as_ref().unwrap().author.clone();
        let merged = edited.import_csv(b"entry_id,key,en-US\n1,items.coin,{count} pieces\n").unwrap();
        assert_eq!(merged.entries[0].translations["en-US"], "{count} pieces");
        assert_eq!(merged.entries[0].plural_translations, edited.entries[0].plural_translations);

        // Layout renders the plural toggle button and preview cleanly.
        let mut tree = UiTree::new();
        let root = tables::build(&mut tree, &app, &state, &asset, 240.0, 480.0);
        tree.set_root(root);
        tree.compute_layout(240.0, 480.0);
        let toggle = tree.iter().find_map(|(_, node)| (node.name == "Btn_LocEntryPluralToggle_1_en-US").then_some(node)).unwrap();
        assert!(toggle.computed_rect.width > 0.0 && toggle.computed_rect.height > 0.0);
    }
}
