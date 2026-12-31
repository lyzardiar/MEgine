//! A small project-specific string store. The key is always data, never a file name.
use std::{collections::BTreeMap, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native;
pub(crate) mod slots;

const MAX_ENTRIES: usize = 512;
const MAX_KEY: usize = 512;
const MAX_BYTES: usize = 256 * 1024;

/// Each invocation shares its snapshot until the first write. UTF-8 payload
/// size excludes serialization overhead, so the bound applies to JS callers
/// independently of the way a particular host saves the data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocalValues {
    entries: Arc<BTreeMap<String, Arc<str>>>,
    bytes: usize,
}

impl LocalValues {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(AsRef::as_ref)
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.entries, &other.entries)
    }

    pub(crate) fn set(&mut self, key: &str, value: Option<&str>) -> bool {
        if key.len() > MAX_KEY { return false; }
        let old = self.get(key);
        if old == value { return true; }
        let remaining = self.bytes - old.map_or(0, |text| text.len() + key.len());
        if let Some(text) = value {
            if (old.is_none() && self.entries.len() >= MAX_ENTRIES) ||
                text.len() + key.len() > MAX_BYTES - remaining { return false; }
            self.bytes = remaining + key.len() + text.len();
            Arc::make_mut(&mut self.entries).insert(key.to_owned(), Arc::from(text));
        } else {
            self.bytes = remaining;
            Arc::make_mut(&mut self.entries).remove(key);
        }
        true
    }

    pub(crate) fn clear(&mut self) {
        if !self.entries.is_empty() { *self = Self::default(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_storage_quota_and_snapshot_identity_follow_actual_changes() {
        let mut values = LocalValues::default();
        let key = "../关卡";
        let full = "a".repeat(MAX_BYTES - key.len());
        assert!(values.set(key, Some(&full)));
        let copy = values.clone();
        assert!(!values.set("x", Some("")));
        assert!(!values.set(key, Some(&(full.clone() + "a"))));
        assert!(values.set(key, Some(&full)));
        assert!(values.set("", None));
        assert!(values.same_snapshot(&copy));
        assert!(values.set(key, None));
        assert_eq!(copy.get(key), Some(full.as_str()));
        assert!(!values.set(&"中".repeat(MAX_KEY / 3 + 1), Some("")));
        for i in 0..MAX_ENTRIES { assert!(values.set(&i.to_string(), Some("字"))); }
        assert!(!values.set("last", Some("")));
        assert!(values.set("0", Some("")));
        values.clear();
        assert_eq!(values.bytes, 0);
        assert!(values.set("", Some(&"x".repeat(MAX_BYTES))));
    }
}
