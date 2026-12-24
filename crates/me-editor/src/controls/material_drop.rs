//! Project asset drags defer selection until a click, so the original Inspector remains a drop target.
use crate::asset_db::{DiskAssetEntryMaterialExt, MaterialMap, MaterialMapUi, animation::{self, Destination}, material_inspector::{Target, target}};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{CompKind as Kind, DiskAssetEntry, EditorState};
use me_app::App;
use me_ecs::Entity;
use me_render::{MeshRenderer, SceneRenderer};
use me_ui::{UiNodeId, UiTree};
use std::path::Path;

pub(crate) struct Drag {
    owner: Option<Target>,
    revision: u64,
    source: Source,
    hover: Option<(&'static str, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Source { Material, Texture, Animation(Kind) }

fn source(asset: &DiskAssetEntry) -> Option<Source> {
    if asset.is_dir { return None; }
    if asset.is_material() { return Some(Source::Material); }
    if asset.is_material_texture() { return Some(Source::Texture); }
    animation::kind(&asset.path).map(Source::Animation)
}

fn slot(name: &str) -> Option<(&'static str, Source)> {
    match name {
        "MaterialPickBtn" => Some(("MaterialPickBtn", Source::Material)),
        "TimelinePickBtn" => Some(("TimelinePickBtn", Source::Animation(Kind::Timeline))),
        "AnimatorPickBtn" => Some(("AnimatorPickBtn", Source::Animation(Kind::Animator))),
        _ => MaterialMap::ALL.into_iter().find(|map| name == map.button()).map(|map| (map.button(), Source::Texture)),
    }
}

impl Drag {
    fn accepts(&self, state: &EditorState, expected: Source) -> bool {
        self.source == expected && self.revision == state.asset_index_revision
            && self.owner.as_ref().is_some_and(|owner| owner.valid(state) && (matches!(owner, Target::Mesh(_)) || expected == Source::Texture))
    }
}

pub(super) fn begin(state: &mut EditorState, tree: &UiTree, asset: &DiskAssetEntry) -> bool {
    let Some(source) = source(asset) else { return false; };
    if source == Source::Texture && !["InspMaterialBody", "InspMeshRendererBody", "Fold_MaterialBody", "Fold_MeshBody"].iter().any(|id| find_named_rect(tree, id).is_some()) { return false; }
    state.material_drag = Some(Drag { owner: target(state), revision: state.asset_index_revision, source, hover: None });
    true
}

pub(super) fn hover(state: &mut EditorState, tree: Option<&UiTree>, [x, y]: [f32; 2]) {
    if let Some(mut drag) = state.material_drag.take() {
        drag.hover = tree.and_then(|tree| slot(&hover_name(tree, x, y))).map(|(id, expected)| (id, drag.accepts(state, expected)));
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
    let (target, dest) = if let Some((_, expected)) = slot(hit) {
        if !drag.accepts(state, expected) {
            state.status_message = if drag.revision != state.asset_index_revision { "Drop cancelled: Project contents changed" }
                else if drag.source != expected && matches!(expected, Source::Animation(_)) { "Drop a matching Timeline or Animator asset on this field" }
                else if drag.source != expected { "Drop a material on Element 0 or an image on a texture field" }
                else { "Drop cancelled: object is locked or selection changed" }.into();
            return true;
        }
        (match drag.owner { Some(Target::Mesh(_)) => state.inspected_entities().first().copied(), _ => None }, Destination::Field)
    } else if drag.source != Source::Texture && let Some(bits) = hit.strip_prefix("EntityRow_") {
        (bits.parse().ok().map(Entity::from_bits), Destination::Hierarchy)
    } else if drag.source == Source::Material && hit == "scene_view" && !state.scene_is_2d {
        (scene_target(state, app, renderer.as_deref(), tree, cursor), Destination::Hierarchy)
    } else { return false; };
    let index = state.asset_index.iter().position(|item| item.path == path && source(item) == Some(drag.source));
    let Some(index) = index.filter(|_| drag.revision == state.asset_index_revision && path.is_file()) else {
        state.status_message = "Drop cancelled: Project contents changed".into();
        return true;
    };
    match drag.source {
        Source::Texture => {
            if let Some(map) = MaterialMap::ALL.into_iter().find(|map| hit == map.button()) { state.assign_project_texture(index, map, app, renderer); }
        }
        Source::Animation(kind) => {
            if let Some(e) = target && let Err(err) = state.apply_animation(e, kind, path, app, dest) {
                state.log("ERR", format!("Apply {} failed: {err}", kind.label()));
            }
        }
        Source::Material => {
            if let Some(e) = target.filter(|e| app.world.get::<MeshRenderer>(*e).is_some()) {
                let result = if dest == Destination::Field { state.apply_material(path, app, renderer) }
                    else { state.apply_material_to(&[e], path, app, renderer) };
                if let Err(error) = result { state.log("ERR", format!("Apply material failed: {error}")); }
            } else { state.status_message = "Drop on an object with a Mesh Renderer".into(); }
        }
    }
    true
}
