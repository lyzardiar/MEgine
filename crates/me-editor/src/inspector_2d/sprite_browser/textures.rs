//! MeshRenderer uses texture layers, not Sprite regions. Browsing only reads the index.
//! Validate the selected asset once, immediately before using the existing upload and Undo path.
use super::{App, Choice, EditorState, Entity, Identity, OpenMenu, SceneRenderer, browser};
use crate::inspector_actions::material;
use me_render::MeshRenderer;
use std::collections::HashSet;

#[derive(Clone)]
pub(super) struct Target {
    pub(super) normal: bool,
    before: u32,
    source: Option<me_scene::MeshTextureRef>,
    revision: u64,
}

impl Target {
    pub(super) fn menu(&self) -> OpenMenu {
        if self.normal { OpenMenu::NormalTexPick } else { OpenMenu::AlbedoTexPick }
    }

    pub(super) fn anchor(&self) -> &'static str {
        if self.normal { "NormalTexPickBtn" } else { "AlbedoTexPickBtn" }
    }

    pub(super) fn apply(self, state: &mut EditorState, app: &mut App, owner: Entity, index: usize, renderer: Option<&mut SceneRenderer>) {
        let b = &state.sprite_browser;
        let choice = &b.choices[index];
        let current = state.skin_ui.mesh_menu_owner == Some((self.menu(), owner))
            && state.open_menu == self.menu() && state.project_root == b.project && state.assets_root == b.mount
            && state.asset_index_revision == self.revision && material::editable(state, app, owner)
            && app.world.get::<me_scene::MeshTextureRefs>(owner).and_then(|r| r.get(self.normal)) == self.source.as_ref()
            && app.world.get::<MeshRenderer>(owner).is_some_and(|mesh| self.source.is_some() || layer(mesh, self.normal) == self.before);
        let asset = choice.index;
        let verified = (current && index != 0).then(|| verify(state, choice)).flatten();
        state.close_menus();
        if !current || index != 0 && verified.is_none() {
            state.log("WARN", "Material or texture changed. Refresh Project and reopen the texture picker.");
        } else if index == 0 {
            material::texture(state, app, owner, self.normal, 0);
        } else {
            state.assign_project_texture(asset, self.normal, app, renderer);
        }
    }
}

fn layer(mesh: &MeshRenderer, normal: bool) -> u32 {
    if normal { mesh.normal_tex } else { mesh.albedo_tex }
}

// Keep the parent chain and plain source pinned through assignment. Unlike a Sprite
// picker, accepting a Texture never has to create or convert an import sidecar.
fn verify(state: &EditorState, choice: &Choice) -> Option<Vec<std::fs::File>> {
    let entry = state.asset_index.get(choice.index)?;
    if entry.is_dir || entry.name != choice.label || state.rel_path(&entry.path) != choice.path
        || !crate::canvas_ops::mesh_texture_asset(&entry.path) { return None; }
    let expected = choice.identity.as_ref()?.guid;
    if state.asset_refresh.sprite_guid(choice.index) != expected { return None; }
    let mut pins = crate::asset_db::creation::pin_folder(state, entry.path.parent()?).ok()?;
    pins.push(me_project::open_plain_file(&entry.path, false, false).ok()?);
    let sidecar = me_asset::AssetMeta::sidecar_path(&entry.path);
    match std::fs::symlink_metadata(sidecar) {
        Ok(_) => {
            let guid = expected?;
            if guid.is_zero() || state.sprite_picker_guid_indices.get(&guid) != Some(&Some(choice.index))
                || me_asset::project_scan::sprite_meta(&entry.path)?.guid != guid { return None; }
        }
        Err(e) if expected.is_none() && e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return None,
    }
    Some(pins)
}

pub(crate) fn open_texture(state: &mut EditorState, app: &App, normal: bool) {
    let Some(owner) = state.inspected_entity().filter(|&e| material::editable(state, app, e)) else { return };
    let Some(mesh) = app.world.get::<MeshRenderer>(owner) else { return };
    let source = app.world.get::<me_scene::MeshTextureRefs>(owner).and_then(|r| r.get(normal)).cloned();
    let current = source.as_ref().and_then(|r| state.project_map_path(r));
    let target = Target { normal, before: layer(mesh, normal), source, revision: state.asset_index_revision };
    let prefix = if normal { "PickNormTex" } else { "PickAlbTex" };
    let mut used = HashSet::new();
    me_scene::mesh_textures::runtime::visit(&app.world, |entity, refs, _| {
        if app.world.get::<me_scene::TransientSceneEntity>(entity).is_none()
            && let Some(path) = refs.get(normal).and_then(|source| state.project_map_path(source)) {
            used.insert(path);
        }
    });
    let mut b = browser(state, owner);
    b.choices.push(Choice { id: format!("{prefix}_None"), label: "None".into(), search: "none".into(),
        path: String::new(), index: usize::MAX, slice: 0, scene: true, identity: None });
    let mut cursor = 0;
    for (index, entry) in state.asset_index.iter().enumerate() {
        if entry.is_dir || !crate::canvas_ops::mesh_texture_asset(&entry.path) || !entry.path.starts_with(&state.assets_root) { continue; }
        let path = state.rel_path(&entry.path);
        if current.as_ref() == Some(&path) { cursor = b.choices.len(); }
        let scene = used.contains(&path);
        b.choices.push(Choice { id: format!("{prefix}_Asset_{index}"), search: path.to_lowercase(), path,
            label: entry.name.clone(), index, slice: 0, scene,
            identity: Some(Identity::new(state.asset_refresh.sprite_guid(index), None)) });
    }
    b.filter();
    b.cursor.set(cursor);
    state.submenu_id = None;
    state.menu_navigation.reset();
    state.open_menu = target.menu();
    state.skin_ui.mesh_menu_owner = Some((target.menu(), owner));
    b.texture = Some(target);
    state.sprite_browser = b;
}
