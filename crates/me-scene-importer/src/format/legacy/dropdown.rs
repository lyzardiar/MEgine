use crate::{DropdownOption, SerializedUiDropdown, UiDropdownData};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize, Serialize};

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(transparent))]
#[repr(transparent)]
pub(super) struct DropdownBeforeLocalization(UiDropdownData<crate::CanvasEntityBinding, OptionBeforeLocalization>);

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(super) struct OptionBeforeLocalization {
    text: String,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    interactable: bool,
}

#[cfg(test)]
impl Default for OptionBeforeLocalization {
    fn default() -> Self {
        Self { text: String::new(), sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, interactable: true }
    }
}

impl From<DropdownBeforeLocalization> for SerializedUiDropdown {
    fn from(old: DropdownBeforeLocalization) -> Self {
        old.0.map_options_and_bindings(|option| DropdownOption {
            text: option.text, sprite_guid: option.sprite_guid, sprite_path: option.sprite_path,
            sprite_slice_id: option.sprite_slice_id, interactable: option.interactable, localization_key: String::new(),
        }, |binding| binding)
    }
}

#[cfg(test)]
impl From<SerializedUiDropdown> for DropdownBeforeLocalization {
    fn from(current: SerializedUiDropdown) -> Self {
        Self(current.map_options_and_bindings(|option| OptionBeforeLocalization {
            text: option.text, sprite_guid: option.sprite_guid, sprite_path: option.sprite_path,
            sprite_slice_id: option.sprite_slice_id, interactable: option.interactable,
        }, |binding| binding))
    }
}
