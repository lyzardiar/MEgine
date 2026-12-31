//! Named save slots with checksummed JSON envelopes, schema versions, and backup fallback.

mod format;
pub(crate) mod bridge;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
#[cfg(any(test, target_arch = "wasm32"))]
mod web_scope;

pub(crate) const FORMAT_VERSION: u32 = 1;
pub(crate) const DEFAULT_SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_SLOTS: usize = 64;
pub(crate) const MAX_SLOT_NAME_BYTES: usize = 64;
pub(crate) const MAX_APP_VERSION_BYTES: usize = 64;
pub(crate) const MAX_DATA_BYTES: usize = 512 * 1024;
pub(crate) const MAX_THUMBNAIL_BYTES: usize = 256 * 1024;
pub(crate) const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl SlotError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotMetadata {
    pub(crate) slot: String,
    pub(crate) updated_at: u64,
    pub(crate) schema_version: u32,
    pub(crate) app_version: Option<String>,
    pub(crate) size_bytes: usize,
    pub(crate) has_thumbnail: bool,
    pub(crate) thumbnail_bytes: usize,
    pub(crate) thumbnail: Option<Vec<u8>>,
    pub(crate) checksum: String,
    pub(crate) recovered_from_backup: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlotRecord {
    pub(crate) format: u32,
    pub(crate) slot: String,
    pub(crate) updated_at: u64,
    pub(crate) schema_version: u32,
    pub(crate) app_version: Option<String>,
    pub(crate) thumbnail: Option<Vec<u8>>,
    pub(crate) data_json: String,
    pub(crate) checksum: String,
}

impl SlotRecord {
    pub(crate) fn into_metadata(self, include_thumbnail: bool, recovered_from_backup: bool) -> SlotMetadata {
        let thumbnail_bytes = self.thumbnail.as_deref().map_or(0, <[u8]>::len);
        let has_thumbnail = thumbnail_bytes > 0;
        SlotMetadata {
            slot: self.slot,
            updated_at: self.updated_at,
            schema_version: self.schema_version,
            app_version: self.app_version,
            size_bytes: self.data_json.len(),
            has_thumbnail,
            thumbnail_bytes,
            thumbnail: include_thumbnail.then_some(self.thumbnail).flatten(),
            checksum: self.checksum,
            recovered_from_backup,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SaveRequest {
    pub(crate) slot: String,
    pub(crate) data_json: String,
    pub(crate) schema_version: u32,
    pub(crate) app_version: Option<String>,
    pub(crate) thumbnail: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoadedSlot {
    pub(crate) data_json: String,
    pub(crate) meta: SlotMetadata,
}

pub(crate) fn validate_slot_name(slot: &str) -> Result<(), SlotError> {
    if slot.is_empty() || slot.len() > MAX_SLOT_NAME_BYTES {
        return Err(SlotError::new("invalidSlot", "Save slot name must be 1 to 64 UTF-8 bytes"));
    }
    if slot != slot.trim() || matches!(slot, "." | "..") {
        return Err(SlotError::new("invalidSlot", "Save slot name cannot have leading or trailing whitespace or be '.'/'..'"));
    }
    if slot.chars().any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err(SlotError::new("invalidSlot", "Save slot name contains forbidden characters"));
    }
    Ok(())
}

pub(crate) fn validate_save_request(request: &mut SaveRequest) -> Result<(), SlotError> {
    validate_slot_name(&request.slot)?;
    if request.data_json.is_empty() {
        return Err(SlotError::new("invalidData", "Save slot data must be valid JSON"));
    }
    if request.data_json.len() > MAX_DATA_BYTES {
        return Err(SlotError::new("tooLarge", "Save slot data exceeds 512 KiB"));
    }
    if let Some(version) = request.app_version.as_deref() {
        if version.len() > MAX_APP_VERSION_BYTES || version.chars().any(char::is_control) {
            return Err(SlotError::new("invalidData", "Save slot appVersion must be at most 64 bytes without control characters"));
        }
    }
    if let Some(bytes) = request.thumbnail.as_ref() {
        if bytes.is_empty() {
            request.thumbnail = None;
        } else if bytes.len() > MAX_THUMBNAIL_BYTES {
            return Err(SlotError::new("tooLarge", "Save slot thumbnail exceeds 256 KiB"));
        }
    }
    Ok(())
}

pub(crate) fn slot_id(slot: &str) -> String {
    blake3::hash(slot.as_bytes()).to_hex().to_string()
}

pub(crate) fn compute_checksum(record: &SlotRecord) -> String {
    let mut hasher = blake3::Hasher::new();
    let feed = |hasher: &mut blake3::Hasher, bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    hasher.update(b"MEngineSaveSlotV1\0");
    hasher.update(&record.format.to_le_bytes());
    feed(&mut hasher, record.slot.as_bytes());
    hasher.update(&record.schema_version.to_le_bytes());
    match record.app_version.as_deref() {
        Some(version) => {
            hasher.update(&[1]);
            feed(&mut hasher, version.as_bytes());
        }
        None => { hasher.update(&[0]); }
    }
    hasher.update(&record.updated_at.to_le_bytes());
    hasher.update(&(record.data_json.len() as u64).to_le_bytes());
    match record.thumbnail.as_deref() {
        Some(bytes) => {
            hasher.update(&[1]);
            feed(&mut hasher, bytes);
        }
        None => { hasher.update(&[0]); }
    }
    feed(&mut hasher, record.data_json.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub(crate) fn encode_record(request: SaveRequest, updated_at: u64) -> Result<(SlotRecord, Vec<u8>), SlotError> {
    let mut record = SlotRecord {
        format: FORMAT_VERSION,
        slot: request.slot,
        updated_at,
        schema_version: request.schema_version,
        app_version: request.app_version,
        thumbnail: request.thumbnail,
        data_json: request.data_json,
        checksum: String::new(),
    };
    record.checksum = compute_checksum(&record);
    let bytes = format::encode(&record);
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(SlotError::new("tooLarge", "Encoded save slot exceeds 2 MiB"));
    }
    Ok((record, bytes))
}

pub(crate) fn decode_and_verify(bytes: &[u8], expected_slot: Option<&str>, expected_id: Option<&str>) -> Result<SlotRecord, SlotError> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(SlotError::new("corrupted", "Save slot file exceeds maximum size"));
    }
    let record = format::decode(bytes).map_err(|msg| SlotError::new("corrupted", msg))?;
    if record.format != FORMAT_VERSION {
        return Err(SlotError::new("corrupted", "Unsupported save slot format version"));
    }
    validate_slot_name(&record.slot).map_err(|_| SlotError::new("corrupted", "Save slot envelope contains an invalid slot name"))?;
    if let Some(expected) = expected_slot && record.slot != expected {
        return Err(SlotError::new("corrupted", "Save slot name does not match requested slot"));
    }
    if let Some(expected) = expected_id && slot_id(&record.slot) != expected {
        return Err(SlotError::new("corrupted", "Save slot name does not match storage identifier"));
    }
    if record.data_json.len() > MAX_DATA_BYTES {
        return Err(SlotError::new("corrupted", "Save slot data exceeds maximum size"));
    }
    if record.app_version.as_deref().is_some_and(|v| v.len() > MAX_APP_VERSION_BYTES || v.chars().any(char::is_control)) {
        return Err(SlotError::new("corrupted", "Save slot appVersion is invalid"));
    }
    if record.thumbnail.as_deref().is_some_and(|b| b.is_empty() || b.len() > MAX_THUMBNAIL_BYTES) {
        return Err(SlotError::new("corrupted", "Save slot thumbnail is invalid"));
    }
    if compute_checksum(&record) != record.checksum {
        return Err(SlotError::new("corrupted", "Save slot checksum mismatch"));
    }
    Ok(record)
}

pub(crate) fn sort_metadata(items: &mut [SlotMetadata]) {
    items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.slot.cmp(&b.slot)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request() -> SaveRequest {
        SaveRequest {
            slot: "auto-1".into(),
            data_json: r#"{"level":3,"name":"冰原","items":[1,true,null]}"#.into(),
            schema_version: 2,
            app_version: Some("1.2.3".into()),
            thumbnail: Some(vec![0, 1, 2, 250, 255]),
        }
    }

    #[test]
    fn slot_name_validation_rejects_paths_and_control_chars() {
        for valid in ["slot-1", "AutoSave", "存档 1", "a.b_c"] {
            assert!(validate_slot_name(valid).is_ok(), "{valid}");
        }
        for invalid in ["", " ", " a", "a ", ".", "..", "a/b", "a\\b", "a:b", "a\0b", "a\nb"] {
            assert!(validate_slot_name(invalid).is_err(), "{invalid:?}");
        }
        assert!(validate_slot_name(&"x".repeat(MAX_SLOT_NAME_BYTES + 1)).is_err());
    }

    #[test]
    fn envelope_round_trip_and_checksum_verification() {
        let mut req = sample_request();
        validate_save_request(&mut req).unwrap();
        let (record, bytes) = encode_record(req, 1_735_600_000_123).unwrap();
        let decoded = decode_and_verify(&bytes, Some("auto-1"), Some(&slot_id("auto-1"))).unwrap();
        assert_eq!(decoded, record);
        let without_thumb = decoded.clone().into_metadata(false, false);
        assert!(without_thumb.has_thumbnail);
        assert_eq!(without_thumb.thumbnail_bytes, 5);
        assert_eq!(without_thumb.thumbnail, None);
        let with_thumb = decoded.into_metadata(true, true);
        assert_eq!(with_thumb.thumbnail, Some(vec![0, 1, 2, 250, 255]));
        assert!(with_thumb.recovered_from_backup);

        assert!(decode_and_verify(&bytes, Some("other"), None).is_err());
        let mut tampered = bytes.clone();
        let pos = tampered.windows(2).position(|w| w == b"3,").unwrap();
        tampered[pos] = b'4';
        assert_eq!(decode_and_verify(&tampered, Some("auto-1"), None).unwrap_err().code, "corrupted");

        let mut truncated = bytes;
        truncated.pop();
        assert_eq!(decode_and_verify(&truncated, Some("auto-1"), None).unwrap_err().code, "corrupted");
    }

    #[test]
    fn empty_thumbnail_is_normalized_to_none_and_oversize_rejected() {
        let mut req = SaveRequest {
            slot: "s".into(),
            data_json: "{}".into(),
            schema_version: 1,
            app_version: None,
            thumbnail: Some(Vec::new()),
        };
        validate_save_request(&mut req).unwrap();
        assert_eq!(req.thumbnail, None);
        let (_, bytes) = encode_record(req, 0).unwrap();
        let decoded = decode_and_verify(&bytes, Some("s"), None).unwrap();
        let meta = decoded.into_metadata(true, false);
        assert!(!meta.has_thumbnail);
        assert_eq!(meta.thumbnail_bytes, 0);
        assert_eq!(meta.thumbnail, None);

        let mut big = sample_request();
        big.data_json = format!("\"{}\"", "a".repeat(MAX_DATA_BYTES));
        assert_eq!(validate_save_request(&mut big).unwrap_err().code, "tooLarge");
        let mut big_thumb = sample_request();
        big_thumb.thumbnail = Some(vec![7; MAX_THUMBNAIL_BYTES + 1]);
        assert_eq!(validate_save_request(&mut big_thumb).unwrap_err().code, "tooLarge");
    }
}
