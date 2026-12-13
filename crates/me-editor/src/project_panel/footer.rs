use super::{EditorState, asset_icon, ic, pk};
use std::{
    cell::{Ref, RefCell},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Selection {
    cached: RefCell<Option<Asset>>,
    #[cfg(test)]
    pub(super) rebuilds: std::cell::Cell<usize>,
}

pub(super) struct Asset {
    revision: u64,
    mount: PathBuf,
    project: PathBuf,
    path: PathBuf,
    pub(super) icon: (char, [f32; 4]),
    pub(super) label: String,
}

impl Selection {
    pub(super) fn selected(&self, state: &EditorState, path: &Path) -> Ref<'_, Asset> {
        if self.cached.borrow().as_ref().is_none_or(|asset| {
            asset.revision != state.asset_index_revision
                || asset.mount != state.assets_root
                || asset.project != state.project_root
                || asset.path != path
        }) {
            let icon = state
                .asset_index
                .iter()
                .find(|entry| entry.path == path)
                .map_or((ic::FILE, pk::MUTED), |entry| asset_icon(entry, false));
            self.cached.replace(Some(Asset {
                revision: state.asset_index_revision,
                mount: state.assets_root.clone(),
                project: state.project_root.clone(),
                path: path.to_owned(),
                icon,
                label: if me_asset::physics_material_2d::is_material_path(path) {
                    format!("{} · {}", state.asset_rel(path), crate::asset_db::creation::physics_material_2d::LABEL)
                } else {
                    state.asset_rel(path)
                },
            }));
            #[cfg(test)]
            self.rebuilds.set(self.rebuilds.get() + 1);
        }
        Ref::map(self.cached.borrow(), |cached| cached.as_ref().unwrap())
    }
}
