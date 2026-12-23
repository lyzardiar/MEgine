//! Material and texture drags share Project's click threshold. Only a completed drop edits a mesh.
use crate::asset_db::{MaterialMap, MaterialMapUi, material_inspector::{Target, target}};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{DiskAssetEntry, EditorState};
use me_app::App;
use me_ecs::Entity;
use me_render::{MeshRenderer, SceneRenderer};
use me_ui::{UiNodeId, UiTree};
use std::path::Path;

pub(crate) struct Drag {
    owner: Option<Target>,
    revision: u64,
    material: bool,
    hover: Option<(&'static str, bool)>,
}

fn slot(name: &str) -> Option<(&'static str, Option<MaterialMap>)> {
    if name == "MaterialPickBtn" { return Some(("MaterialPickBtn", None)); }
    MaterialMap::ALL.into_iter().find(|map| name == map.button()).map(|map| (map.button(), Some(map)))
}

impl Drag {
    fn accepts(&self, state: &EditorState, map: Option<MaterialMap>) -> bool {
        self.material == map.is_none() && self.revision == state.asset_index_revision && self.owner == target(state)
            && self.owner.as_ref().is_some_and(|owner| !matches!(owner, Target::Mesh(e) if state.locked_entities.contains(&e.to_bits())))
    }
}

pub(super) fn begin(state: &mut EditorState, tree: &UiTree, asset: &DiskAssetEntry) -> bool {
    let material = asset.is_material();
    if !material && (!asset.is_material_texture() || find_named_rect(tree, "InspMaterialBody").is_none() && find_named_rect(tree, "InspMeshRendererBody").is_none()) { return false; }
    state.material_drag = Some(Drag { owner: target(state), revision: state.asset_index_revision, material, hover: None });
    true
}

pub(super) fn hover(state: &mut EditorState, tree: Option<&UiTree>, [x, y]: [f32; 2]) {
    if let Some(mut drag) = state.material_drag.take() {
        drag.hover = tree.and_then(|tree| slot(&hover_name(tree, x, y))).map(|(id, map)| (id, drag.accepts(state, map)));
        state.material_drag = Some(drag);
    }
}

pub(crate) fn highlight(state: &EditorState, tree: &mut UiTree, field: UiNodeId) {
    let Some((id, valid)) = state.material_drag.as_ref().and_then(|drag| drag.hover) else { return; };
    let node = tree.get_mut(field).unwrap();
    if node.name != id { return; }
    node.style.border_width = 2.0;
    node.style.border_color = if valid { crate::theme_ext::pk::OK } else { crate::theme_ext::pk::ERR };
}

fn scene_target(state: &EditorState, app: &mut App, renderer: Option<&SceneRenderer>, tree: &UiTree, cursor: [f32; 2]) -> Option<Entity> {
    let ray = crate::gizmo_drag::scene_ray(state, cursor, find_named_rect(tree, "scene_view")?);
    let drawn: std::collections::HashSet<_> = app.world.resource::<me_render::ExtractedScene>().draws.iter().map(|draw| draw.entity).collect();
    let visible = |e: Entity| drawn.contains(&e) && !state.hidden_entities.contains(&e.to_bits());
    let hit = match renderer {
        Some(renderer) => renderer.pick_entity_ray_exact(&mut app.world, ray, visible),
        None => me_render::pick_entity_ray_filtered(&mut app.world, ray, visible),
    }?;
    Some(hit.entity)
}

pub(super) fn drop_asset(drag: Drag, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, tree: &UiTree, cursor: [f32; 2], hit: &str, path: &Path) -> bool {
    let (target, map) = if let Some((_, map)) = slot(hit) {
        if !drag.accepts(state, map) {
            state.status_message = if drag.revision != state.asset_index_revision { "Drop cancelled: Project contents changed" }
                else if drag.material != map.is_none() { "Drop a material on Element 0 or an image on a texture field" }
                else { "Drop cancelled: object is locked or selection changed" }.into();
            return true;
        }
        (match drag.owner { Some(Target::Mesh(e)) => Some(e), _ => None }, map)
    } else if drag.material && hit.starts_with("EntityRow_") {
        (hit["EntityRow_".len()..].parse().ok().map(Entity::from_bits), None)
    } else if drag.material && hit == "scene_view" && !state.scene_is_2d {
        (scene_target(state, app, renderer.as_deref(), tree, cursor), None)
    } else { return false; };
    let index = state.asset_index.iter().position(|item| item.path == path && if drag.material { item.is_material() } else { item.is_material_texture() });
    let Some(index) = index.filter(|_| drag.revision == state.asset_index_revision && path.is_file()) else {
        state.status_message = "Drop cancelled: Project contents changed".into();
        return true;
    };
    if let Some(map) = map {
        state.assign_project_texture(index, map, app, renderer);
    } else if let Some(target) = target.filter(|e| app.world.get::<MeshRenderer>(*e).is_some()) {
        if let Err(error) = state.apply_material_to(target, path, app, renderer) { state.log("ERR", format!("Apply material failed: {error}")); }
    } else {
        state.status_message = "Drop on an object with a Mesh Renderer".into();
    }
    true
}
