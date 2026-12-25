//! Override controls for authored font references and Sprite Swap banks.

use super::{button, enabled, field_row, locate, mark_label, strip};
use crate::font_watcher::MAX_FALLBACKS;
use crate::inspector_canvas_sprite_swap::{self as swap, Control, Field};
use crate::state::EditorState;
use me_app::App;
use me_ecs::Entity;
use me_scene::PrefabInstanceNode;
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

enum AssetField { Font, Fallbacks, Transition(Control), Bank(Control, usize) }

impl AssetField {
    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "ui_text.font" => Self::Font,
            "ui_text.fallback_fonts" => Self::Fallbacks,
            "ui_button.transition" => Self::Transition(Control::Button),
            "ui_toggle.transition" => Self::Transition(Control::Toggle),
            "ui_button.sprites" => Self::Bank(Control::Button, 0),
            "ui_toggle.sprites" => Self::Bank(Control::Toggle, 0),
            "ui_toggle.on_sprites" => Self::Bank(Control::Toggle, 1),
            _ => return None,
        })
    }

    fn controls(self) -> Vec<String> {
        match self {
            Self::Font => ["UiTextFontPickBtn", "UiTextFontResetBtn", "UiTextFontRestoreDefaultBtn", "UiTextFontRebindBtn"].map(String::from).into(),
            Self::Fallbacks => {
                let mut controls: Vec<_> = ["Fold_UiTextFallbacks", "UiTextFbAddBtn", "UiTextFbClearAllBtn", "UiTextMissingGlyphAddBtn"].map(String::from).into();
                controls.extend((0..MAX_FALLBACKS).flat_map(|i| ["Pick", "Up", "Down", "Remove"].map(|op| format!("UiTextFb{op}_{i}"))));
                controls
            }
            Self::Transition(kind) => vec![swap::id(kind, Field::Mode)],
            Self::Bank(kind, bank) => {
                let count = swap::STATES.len();
                (bank * count..(bank + 1) * count).flat_map(|i| [swap::id(kind, Field::Slot(i)), swap::id(kind, Field::Clear(i))]).collect()
            }
        }
    }

    fn anchor(&self, tree: &UiTree, key: &str) -> Option<(UiNodeId, String)> {
        let row = match *self {
            Self::Font => field_row(tree, locate(tree, "UiTextFontPickBtn")?, key, false),
            Self::Fallbacks => locate(tree, "FontStackHeader")?,
            Self::Transition(kind) => tree.get(locate(tree, &swap::id(kind, Field::Mode))?)?.parent?,
            Self::Bank(kind, bank) => locate(tree, &kind.bank_header(bank))?,
        };
        let node = tree.get(row)?;
        let title = node.children.iter().copied().find(|&id| tree.get(id).is_some_and(|child| child.name.ends_with("::title")));
        Some((title.unwrap_or(row), node.name.clone()))
    }
}

pub(in crate::inspector_panel::prefab) fn is_field(key: &str) -> bool { AssetField::from_key(key).is_some() }

pub(super) fn controls(key: &str) -> Vec<String> {
    let Some(field) = AssetField::from_key(key) else { return Vec::new(); };
    let mut controls = field.controls();
    controls.push(format!("RevertField_{key}"));
    controls
}

pub(super) fn decorate(tree: &mut UiTree, app: &App, state: &EditorState, node: &PrefabInstanceNode, entity: Entity, key: &str) -> bool {
    let Some(field) = AssetField::from_key(key) else { return false; };
    if !node.overridden_fields.contains(key) { return true; }
    let Some((anchor, row)) = field.anchor(tree, key) else { return true; };
    let height = tree.get(anchor).unwrap().style.height.unwrap_or(24.0);
    strip(tree, anchor, &row, -6.0, height);
    mark_label(tree, anchor, false);
    let mut hits = state.prefab_ui.field_hits.borrow_mut();
    hits.push((row, key.into()));
    hits.extend(field.controls().into_iter().filter(|id| locate(tree, id).is_some()).map(|id| (id, key.into())));
    let revert = format!("RevertField_{key}");
    button(tree, state, anchor, &revert, "", Some(ic::ROTATE_CCW), [super::super::FIELD_REVERT_WIDTH, 20.0], enabled(&revert, app, state, entity), false);
    true
}
