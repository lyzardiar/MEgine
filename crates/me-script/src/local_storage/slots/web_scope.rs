use super::SlotError;

const PRIMARY_SUFFIX: &str = ".slot";
const BACKUP_SUFFIX: &str = ".bak";

pub(super) struct WebSlotKeys(String);

impl WebSlotKeys {
    pub(super) fn new(deployment: &str) -> Result<Self, SlotError> {
        let deployment = deployment.split(['?', '#']).next().unwrap_or_default();
        let authority = deployment.strip_prefix("https://").or_else(|| deployment.strip_prefix("http://"));
        if authority.is_none_or(|rest| rest.split('/').next().unwrap_or_default().is_empty()) {
            return Err(SlotError::new("unavailable", "Browser save slots require a stable HTTP(S) application URL"));
        }
        let id = blake3::hash(deployment.as_bytes()).to_hex();
        Ok(Self(format!("mengine.save.v2.{id}.")))
    }

    pub(super) fn pair(&self, id: &str) -> (String, String) {
        (format!("{}{id}{PRIMARY_SUFFIX}", self.0), format!("{}{id}{BACKUP_SUFFIX}", self.0))
    }

    pub(super) fn slot_id<'a>(&self, key: &'a str) -> Option<&'a str> {
        let name = key.strip_prefix(&self.0)?;
        let id = name.strip_suffix(PRIMARY_SUFFIX).or_else(|| name.strip_suffix(BACKUP_SUFFIX))?;
        (id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_storage::slots::slot_id;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn same_origin_apps_isolate_reads_lists_writes_and_deletes() {
        let first = WebSlotKeys::new("https://games.example/one/index.html").unwrap();
        let second = WebSlotKeys::new("https://games.example/two/index.html").unwrap();
        let id = slot_id("autosave");
        let (first_primary, first_backup) = first.pair(&id);
        let (second_primary, second_backup) = second.pair(&id);
        let legacy = format!("mengine.save.v1.{id}.slot");
        let mut storage = BTreeMap::from([
            (first_primary.clone(), "one"), (first_backup.clone(), "one previous"),
            (second_primary.clone(), "two"), (second_backup.clone(), "two previous"),
            (legacy.clone(), "legacy"),
        ]);
        assert_eq!(storage.insert(first_primary.clone(), "one updated"), Some("one"));
        assert_eq!(storage.get(&second_primary), Some(&"two"));
        assert_eq!(storage.keys().filter_map(|key| first.slot_id(key)).collect::<BTreeSet<_>>(), BTreeSet::from([id.as_str()]));
        assert_eq!(first.slot_id(&second_primary), None);
        assert_eq!(first.slot_id(&legacy), None);
        storage.remove(&first_primary);
        storage.remove(&first_backup);
        assert_eq!(storage.get(&second_backup), Some(&"two previous"));
        assert_eq!(storage.get(&legacy), Some(&"legacy"));
    }

    #[test]
    fn embedded_app_urls_ignore_query_and_fragment_and_require_stable_identity() {
        let id = slot_id("autosave");
        let initial = WebSlotKeys::new("https://games.example/client/first.js?version=1#start").unwrap();
        let later = WebSlotKeys::new("https://games.example/client/first.js?version=2#other").unwrap();
        let other = WebSlotKeys::new("https://games.example/client/second.js").unwrap();
        assert_eq!(initial.pair(&id), later.pair(&id));
        assert_ne!(initial.pair(&id), other.pair(&id));
        for deployment in ["", "about:srcdoc", "blob:https://games.example/generated", "https:///no-host"] {
            assert!(WebSlotKeys::new(deployment).is_err());
        }
    }
}
