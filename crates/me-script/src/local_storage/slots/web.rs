//! Browser `localStorage` backend for save slots with checksum verification and backup fallback.

use super::{
    LoadedSlot, MAX_SLOTS, SaveRequest, SlotError, SlotMetadata, SlotRecord,
    decode_and_verify, encode_record, slot_id, sort_metadata, validate_save_request,
    validate_slot_name,
};
use js_sys::{Function, Reflect};
use std::collections::BTreeSet;
use wasm_bindgen::{JsCast, JsValue};

use super::web_scope::WebSlotKeys;

struct BrowserStorage {
    target: JsValue,
    keys: WebSlotKeys,
    get_item: Function,
    set_item: Function,
    remove_item: Function,
    key: Function,
}

impl BrowserStorage {
    fn open() -> Result<Self, SlotError> {
        let global = js_sys::global();
        let embedded = Reflect::get(&global, &JsValue::from_str("__MENGINE_SAVE_STORAGE_BASE__")).ok().and_then(|value| value.as_string());
        let deployment = embedded.or_else(|| {
            Reflect::get(&global, &JsValue::from_str("location")).ok().and_then(|location| {
                let protocol = Reflect::get(&location, &JsValue::from_str("protocol")).ok()?.as_string()?;
                if !matches!(protocol.as_str(), "http:" | "https:") { return None; }
                let origin = Reflect::get(&location, &JsValue::from_str("origin")).ok()?.as_string()?;
                let path = Reflect::get(&location, &JsValue::from_str("pathname")).ok()?.as_string()?;
                Some(format!("{origin}{path}"))
            })
        });
        let keys = WebSlotKeys::new(deployment.as_deref().unwrap_or_default())?;
        let target = Reflect::get(&global, &JsValue::from_str("localStorage"))
            .map_err(|_| SlotError::new("unavailable", "Browser localStorage is unavailable"))?;
        if target.is_undefined() || target.is_null() || !target.is_object() {
            return Err(SlotError::new("unavailable", "Browser localStorage is unavailable"));
        }
        let method = |name: &str| {
            Reflect::get(&target, &JsValue::from_str(name))
                .ok()
                .and_then(|value| value.dyn_into::<Function>().ok())
                .ok_or_else(|| SlotError::new("unavailable", "Browser localStorage API is incomplete"))
        };
        Ok(Self {
            get_item: method("getItem")?,
            set_item: method("setItem")?,
            remove_item: method("removeItem")?,
            key: method("key")?,
            target,
            keys,
        })
    }

    fn length(&self) -> Result<u32, SlotError> {
        let len = Reflect::get(&self.target, &JsValue::from_str("length"))
            .map_err(|_| SlotError::new("ioError", "Could not read localStorage length"))?;
        len.as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| n as u32)
            .ok_or_else(|| SlotError::new("ioError", "Invalid localStorage length"))
    }

    fn key_at(&self, index: u32) -> Result<Option<String>, SlotError> {
        let value = self.key.call1(&self.target, &JsValue::from(index))
            .map_err(|_| SlotError::new("ioError", "Could not enumerate localStorage keys"))?;
        Ok(value.as_string())
    }

    fn get(&self, key: &str) -> Result<Option<String>, SlotError> {
        let value = self.get_item.call1(&self.target, &JsValue::from_str(key))
            .map_err(|_| SlotError::new("ioError", "Could not read from browser localStorage"))?;
        Ok(value.as_string())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SlotError> {
        self.set_item.call2(&self.target, &JsValue::from_str(key), &JsValue::from_str(value))
            .map(|_| ())
            .map_err(classify_write_error)
    }

    fn remove(&self, key: &str) -> Result<(), SlotError> {
        self.remove_item.call1(&self.target, &JsValue::from_str(key))
            .map(|_| ())
            .map_err(|_| SlotError::new("ioError", "Could not delete from browser localStorage"))
    }
}

fn classify_write_error(error: JsValue) -> SlotError {
    let name = Reflect::get(&error, &JsValue::from_str("name")).ok().and_then(|v| v.as_string()).unwrap_or_default();
    let message = Reflect::get(&error, &JsValue::from_str("message")).ok().and_then(|v| v.as_string())
        .unwrap_or_else(|| "Browser localStorage write failed".into());
    if name == "QuotaExceededError" || name == "NS_ERROR_DOM_QUOTA_REACHED" {
        SlotError::new("quotaExceeded", message)
    } else {
        SlotError::new("ioError", message)
    }
}

fn collect_ids(storage: &BrowserStorage) -> Result<BTreeSet<String>, SlotError> {
    let mut ids = BTreeSet::new();
    for index in 0..storage.length()? {
        let Some(name) = storage.key_at(index)? else { continue; };
        if let Some(id) = storage.keys.slot_id(&name) {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids)
}

fn load_pair(storage: &BrowserStorage, id: &str, expected_slot: Option<&str>) -> Result<Option<(SlotRecord, bool)>, SlotError> {
    let (primary, backup) = storage.keys.pair(id);
    let mut saw_corrupt = false;
    if let Some(text) = storage.get(&primary)? {
        match decode_and_verify(text.as_bytes(), expected_slot, Some(id)) {
            Ok(record) => return Ok(Some((record, false))),
            Err(error) => {
                tracing::warn!(%id, code = error.code, message = %error.message, "Primary browser save slot is corrupted; trying backup");
                saw_corrupt = true;
            }
        }
    }
    if let Some(text) = storage.get(&backup)? {
        return decode_and_verify(text.as_bytes(), expected_slot, Some(id))
            .map(|record| Some((record, true)));
    }
    if saw_corrupt {
        Err(SlotError::new("corrupted", "Save slot is corrupted and no valid backup exists"))
    } else {
        Ok(None)
    }
}

pub(crate) fn save(mut request: SaveRequest) -> Result<SlotMetadata, SlotError> {
    validate_save_request(&mut request)?;
    let slot_name = request.slot.clone();
    let id = slot_id(&slot_name);
    let updated_at = js_sys::Date::now().max(0.0) as u64;
    let (record, bytes) = encode_record(request, updated_at)?;
    let encoded = std::str::from_utf8(&bytes)
        .map_err(|_| SlotError::new("ioError", "Encoded save slot is not valid UTF-8"))?;

    let storage = BrowserStorage::open()?;
    let existing = collect_ids(&storage)?;
    if !existing.contains(&id) && existing.len() >= MAX_SLOTS {
        return Err(SlotError::new("slotLimit", "Maximum number of save slots (64) reached"));
    }

    let (primary, backup) = storage.keys.pair(&id);
    if let Some(prev_text) = storage.get(&primary)? {
        if decode_and_verify(prev_text.as_bytes(), Some(&slot_name), Some(&id)).is_ok() {
            storage.set(&backup, &prev_text)?;
        }
    }
    storage.set(&primary, encoded)?;
    Ok(record.into_metadata(false, false))
}

pub(crate) fn load(slot: &str, include_thumbnail: bool) -> Result<LoadedSlot, SlotError> {
    validate_slot_name(slot)?;
    let storage = BrowserStorage::open()?;
    let Some((record, recovered)) = load_pair(&storage, &slot_id(slot), Some(slot))? else {
        return Err(SlotError::new("notFound", "Save slot not found"));
    };
    let data_json = record.data_json.clone();
    let meta = record.into_metadata(include_thumbnail, recovered);
    Ok(LoadedSlot { data_json, meta })
}

pub(crate) fn list(include_thumbnail: bool) -> Result<Vec<SlotMetadata>, SlotError> {
    let storage = BrowserStorage::open()?;
    let mut items = Vec::new();
    for id in collect_ids(&storage)? {
        match load_pair(&storage, &id, None) {
            Ok(Some((record, recovered))) => items.push(record.into_metadata(include_thumbnail, recovered)),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%id, code = error.code, message = %error.message, "Skipping unreadable browser save slot");
            }
        }
    }
    sort_metadata(&mut items);
    Ok(items)
}

pub(crate) fn delete(slot: &str) -> Result<bool, SlotError> {
    validate_slot_name(slot)?;
    let storage = BrowserStorage::open()?;
    let (primary, backup) = storage.keys.pair(&slot_id(slot));
    let existed = storage.get(&primary)?.is_some() || storage.get(&backup)?.is_some();
    storage.remove(&primary)?;
    storage.remove(&backup)?;
    Ok(existed)
}
