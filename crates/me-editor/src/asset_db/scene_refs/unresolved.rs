//! Resolve direct references on demand. Only read sidecars. A missing or moved GUID
//! triggers at most one pass over the Project index per explicit scan, never per frame.
use super::{AssetGuid, EditorState, Hit, scan, script_assets};
use me_app::App;
use me_asset::{ImporterKind, SpriteMode};
use std::collections::{HashMap, HashSet};

struct Identity {
    guid: AssetGuid,
    slices: HashSet<u32>,
}

impl Identity {
    fn supports(&self, slice: u32) -> bool {
        slice == 0 || self.slices.contains(&slice)
    }
}

#[derive(Default)]
struct Index {
    by_path: HashMap<String, Option<Identity>>,
    by_guid: Option<HashMap<AssetGuid, Option<String>>>,
}

impl Index {
    fn read(&mut self, state: &EditorState, path: &str) -> Option<&Identity> {
        self.by_path
            .entry(path.to_owned())
            .or_insert_with(|| {
                let meta = script_assets::safe_meta(state, &state.project_root.join(path))?;
                let slices = if meta.importer == ImporterKind::Sprite && meta.sprite.mode == SpriteMode::Multiple {
                    meta.sprite.slices.iter().map(|s| s.id).collect()
                } else {
                    HashSet::new()
                };
                Some(Identity { guid: meta.guid, slices })
            })
            .as_ref()
    }

    fn resolve(&mut self, state: &EditorState, guid: Option<AssetGuid>, path: &str, slice: u32) -> bool {
        let Some(guid) = guid else {
            return if slice == 0 {
                script_assets::safe_asset(state, path).is_some()
            } else {
                self.read(state, path).is_some_and(|meta| meta.supports(slice))
            };
        };
        if !path.is_empty()
            && let Some(meta) = self.read(state, path)
            && meta.guid == guid
        {
            return meta.supports(slice);
        }
        if self.by_guid.is_none() {
            let mut reverse = HashMap::new();
            for entry in state.asset_index.iter().filter(|entry| !entry.is_dir) {
                let relative = state.rel_path(&entry.path);
                if let Some(meta) = self.read(state, &relative) {
                    // Do not silently choose a replacement when two sidecars own the same GUID.
                    reverse.entry(meta.guid).and_modify(|slot| *slot = None).or_insert(Some(relative));
                }
            }
            self.by_guid = Some(reverse);
        }
        self.by_guid
            .as_ref()
            .and_then(|index| index.get(&guid))
            .and_then(Option::as_ref)
            .and_then(|resolved| self.by_path.get(resolved))
            .and_then(Option::as_ref)
            .is_some_and(|meta| meta.supports(slice))
    }
}

pub(super) fn find(state: &EditorState, app: &App) -> Vec<Hit> {
    let mut index = Index::default();
    scan(state, app, |field, guid, path, slice| {
        if index.resolve(state, guid, path, slice) {
            return None;
        }
        let mut detail = format!("{field} · {path}");
        if slice != 0 {
            detail.push_str(&format!(" #{slice}"));
        }
        if let Some(id) = guid {
            detail.push_str(&format!(" · {id}"));
        }
        Some(detail)
    })
}
