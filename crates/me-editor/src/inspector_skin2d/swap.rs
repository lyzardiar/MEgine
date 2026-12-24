use super::*;
use crate::{inspector_2d::inspector_ui_mask_diag::parents, state::FocusPanel};
use me_asset::{SpritePartCategory2D, SpriteParts2DAsset};
use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpritePartMember2D};
use me_scene::{SceneOp, TransactionBatch};

#[path = "swap_picker.rs"]
mod picker;
#[path = "swap_view.rs"]
mod view;
#[path = "swap_assets.rs"]
mod assets;
#[path = "swap_runtime.rs"]
mod runtime;
pub(crate) use runtime::{observe, queue_request};
use runtime::runtime_report;

pub(crate) use picker::{attach, is_open, keep_picker, key, wheel};
pub(crate) use view::{asset, member, root, mode};

const FOLD: &str = "Fold_SkinSwapRoot";
const LIBRARY: &str = "SkinSwapLibrary";
const MODE: &str = "SkinSwapMode";
const ROOT: &str = "SkinSwapGroupRoot";
const CATEGORY: &str = "SkinSwapCategory";
const AUTHOR: &str = "SkinSwapAuthorPart";
const REQUEST: &str = "SkinSwapRequestPart";
const LOCATE: &str = "SkinSwapLocateLibrary";
const INSPECT: &str = "SkinSwapInspectLibrary";
const INSPECT_MEMBER_LIBRARY: &str = "SkinSwapInspectMemberLibrary";
const SKELETON: &str = "SkinSwapInspectSkeleton";
const SELECT_ROOT: &str = "SkinSwapSelectRoot";
const SELECT_MEMBER: &str = "SkinSwapSelectMember_";

#[derive(Default)]
pub(super) struct Swap {
    draft: Option<DraftBinding>,
    add_root: Option<Entity>,
    owner: Option<Entity>,
    active: usize,
    assets: assets::Catalog,
    requests: runtime::Requests,
    catalog_revision: Option<u64>,
    checked: Option<Instant>,
    disk: Vec<DiskStamp>,
}

#[derive(Clone, Copy)]
struct DraftBinding {
    entity: Entity,
    root: Option<Entity>,
    category: Option<u32>,
}

#[derive(Clone)]
enum Value {
    Library(SharedSpriteSkeleton2D),
    Independent,
    Shared,
    Root(Entity),
    Category(u32),
    Author(u32),
    Request(u32),
}

fn is_picker(id: &str) -> bool { matches!(id, LIBRARY | MODE | ROOT | CATEGORY | AUTHOR | REQUEST) }

pub(super) fn is_asset(path: &Path) -> bool { assets::library_path(path) || assets::skeleton_path(path) }

pub(crate) fn asset_selected(state: &EditorState) -> bool {
    !state.inspector_locked && state.selected_asset.as_deref().is_some_and(is_asset)
        && (matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets) || state.focus_panel == FocusPanel::Inspector && state.skin2d.inspect_asset)
}

pub(crate) fn tab_control(id: &str) -> bool {
    is_picker(id) || matches!(id, FOLD | LOCATE | INSPECT | INSPECT_MEMBER_LIBRARY | SKELETON | SELECT_ROOT | "Fold_SpriteSkin2D" | "Chk_Skin2dEnabled" |
        "Slot_Skin2dRig" | "Btn_Skin2dLocateRig" | "Btn_Skin2dInspectRig" | "Btn_Skin2dRepairRig" | "Chk_Skin2dShowBones" |
        "Chk_Skin2dShowWire" | "Btn_Skin2dSetSimpleMode" | "Btn_Skin2dAddSpriteRenderer" | "RemoveComp_SpriteSkin2D")
        || id.starts_with(SELECT_MEMBER)
}

pub(crate) fn cancel_draft(state: &mut EditorState) -> bool {
    let Some(draft) = state.skin2d.swap.draft.take() else { return false };
    if Some(draft.entity) == state.inspected_entity() { state.canvas_controls.focus = Some(MODE.to_owned()); }
    true
}

pub(crate) fn leave_binding(state: &mut EditorState) {
    cancel_draft(state);
    state.skin2d.swap.add_root = None;
    if is_open(state) { state.close_menus(); }
    state.skin2d.swap.owner = None;
}

pub(crate) fn end_session(state: &mut EditorState, same_selection: bool) {
    if is_open(state) { state.close_menus(); }
    state.skin2d.swap.owner = None;
    state.skin2d.swap.requests = Default::default();
    if state.canvas_controls.focus.as_deref() == Some(REQUEST) {
        state.canvas_controls.focus = same_selection.then(|| AUTHOR.to_owned());
        if same_selection { state.skin2d.reveal = Some(AUTHOR.to_owned()); }
    }
}

pub(super) fn refresh(state: &mut EditorState, app: &App) {
    if state.is_playing {
        observe(state, app);
        return;
    }
    let has_component = |id: Option<me_ecs::bevy_ecs::component::ComponentId>| {
        id.is_some_and(|id| app.world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id)))
    };
    let has_swap_demand = asset_selected(state)
        || is_open(state)
        || state.skin2d.swap.draft.is_some()
        || state.skin2d.swap.add_root.is_some()
        || has_component(app.world.components().component_id::<SharedSpriteSkeleton2D>())
        || has_component(app.world.components().component_id::<SpriteSkin2D>());
    if !has_swap_demand {
        if !state.skin2d.swap.assets.libraries.is_empty() || !state.skin2d.swap.assets.skeletons.is_empty() {
            state.skin2d.swap.assets = assets::Catalog::default();
            state.skin2d.swap.disk.clear();
            state.skin2d.swap.catalog_revision = None;
        }
        return;
    }
    let swap = &mut state.skin2d.swap;
    let changed = swap.catalog_revision != Some(state.asset_index_revision);
    if !changed && swap.checked.is_some_and(|checked| checked.elapsed() < Duration::from_millis(750)) { return; }
    swap.checked = Some(Instant::now());
    let paths: Vec<_> = state.asset_index.iter().filter(|entry| !entry.is_dir).map(|entry| entry.path.as_path()).collect();
    let mut stamps = Vec::new();
    if paths.iter().any(|path| assets::library_path(path) || assets::skeleton_path(path)) {
        stamps.extend(paths.iter().filter(|path| assets::library_path(path) || assets::skeleton_path(path) || crate::canvas_ops::image_asset(path)).map(|path| {
            let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            (path.to_path_buf(), modified(path), modified(&me_asset::AssetMeta::sidecar_path(path)))
        }));
    }
    if changed || swap.disk != stamps {
        swap.assets = assets::Catalog::load(&state.project_root, paths.into_iter());
        swap.catalog_revision = Some(state.asset_index_revision);
        swap.disk = stamps;
    }
}

fn stable_id(app: &App, entity: Entity) -> u64 { me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits()) }

fn group_root(app: &App, id: u64) -> Option<Entity> {
    app.world.iter_entities().find(|entity| entity.contains::<SharedSpriteSkeleton2D>() && stable_id(app, entity.id()) == id).map(|entity| entity.id())
}

fn author_member(app: &App, entity: Entity) -> Option<SpritePartMember2D> { app.world.get::<SpriteSkin2D>(entity)?.shared_member }

fn draft(state: &EditorState, app: &App, entity: Entity) -> DraftBinding {
    if let Some(draft) = state.skin2d.swap.draft.filter(|draft| draft.entity == entity && !state.is_playing) { return draft; }
    let member = author_member(app, entity);
    DraftBinding { entity, root: member.and_then(|m| group_root(app, m.group_root_id)), category: member.map(|m| m.category_id) }
}

fn is_shared(state: &EditorState, app: &App, entity: Entity) -> bool {
    author_member(app, entity).is_some() || state.skin2d.swap.draft.is_some_and(|draft| draft.entity == entity && !state.is_playing)
}

fn occupants(app: &App, root: Entity, category: u32) -> impl Iterator<Item = Entity> + '_ {
    let id = stable_id(app, root);
    app.world.iter_entities().filter_map(move |entity| {
        let member = entity.get::<SpriteSkin2D>()?.shared_member?;
        (member.group_root_id == id && member.category_id == category).then_some(entity.id())
    })
}

fn category(library: &SpriteParts2DAsset, id: u32) -> Option<&SpritePartCategory2D> {
    library.categories.iter().find(|category| category.id == id)
}

fn name(app: &App, entity: Entity) -> &str { crate::timeline_2d_actions::entity_name(&app.world, entity) }

fn group_library<'a>(state: &'a EditorState, app: &App, entity: Entity) -> Option<&'a assets::Library> {
    let binding = app.world.get::<SharedSpriteSkeleton2D>(entity)?;
    state.skin2d.swap.assets.libraries.get(&binding.library_guid)
}

fn renderer_fault(app: &App, entity: Entity) -> Option<&'static str> {
    match app.world.get::<SpriteRenderer>(entity) {
        None => Some("SpriteRenderer is required"),
        Some(sprite) if sprite.draw_mode != SpriteDrawMode::Simple => Some("SpriteRenderer Draw Mode must be Simple"),
        _ => None,
    }
}

fn choices(state: &EditorState, app: &App, id: &str, entity: Entity) -> Vec<picker::Choice> {
    use picker::Choice;
    let context = draft(state, app, entity);
    let author = author_member(app, entity);
    let option = |label: String, value, selected, reason| Choice { label, value, selected, reason };
    match id {
        MODE if !state.is_playing => vec![
            option("Independent Rig".into(), Value::Independent, !is_shared(state, app, entity), None),
            option("Shared".into(), Value::Shared, is_shared(state, app, entity), None),
        ],
        LIBRARY if !state.is_playing => {
            let current = app.world.get::<SharedSpriteSkeleton2D>(entity).map(|root| root.library_guid);
            let mut options: Vec<_> = state.skin2d.swap.assets.libraries.iter().map(|(&guid, asset)| {
                let binding = SharedSpriteSkeleton2D { library_guid: guid, library_path: state.rel_path(&asset.path) };
                option(assets::display_name(&asset.path), Value::Library(binding), current == Some(guid), asset.error().map(str::to_owned))
            }).collect();
            options.sort_by(|a, b| a.label.cmp(&b.label));
            options
        }
        ROOT if !state.is_playing => parents(app, entity)
            .filter(|&root| app.world.get::<SharedSpriteSkeleton2D>(root).is_some())
            .map(|root| {
                let reason = group_library(state, app, root).map_or(Some("Part library could not be resolved"), assets::Library::error);
                option(format!("{} #{}", name(app, root), stable_id(app, root)), Value::Root(root), context.root == Some(root), reason.map(str::to_owned))
            }).collect(),
        CATEGORY if !state.is_playing => {
            let Some(root) = context.root else { return Vec::new(); };
            let Some(library) = group_library(state, app, root).and_then(assets::Library::valid) else { return Vec::new(); };
            library.categories.iter().filter(|cat| context.category == Some(cat.id) || !occupants(app, root, cat.id).any(|other| other != entity))
                .map(|cat| option(format!("{} #{}", cat.name, cat.id), Value::Category(cat.id), context.category == Some(cat.id), None)).collect()
        }
        AUTHOR | REQUEST if state.is_playing == (id == REQUEST) => {
            let Some((root, cat)) = context.root.zip(context.category) else { return Vec::new(); };
            let Some(library) = group_library(state, app, root) else { return Vec::new(); };
            let Some(category) = library.valid().and_then(|lib| category(lib, cat)) else { return Vec::new(); };
            let selected = author.filter(|a| a.group_root_id == stable_id(app, root) && a.category_id == cat).map(|a| a.part_id);
            let binding_fault = renderer_fault(app, entity).or_else(|| (!parents(app, entity).any(|parent| parent == root)).then_some("Member must be a descendant of the group root"))
                .or_else(|| occupants(app, root, cat).any(|other| other != entity).then_some("Category is already occupied"));
            category.parts.iter().map(|part| {
                let value = if id == REQUEST { Value::Request(part.id) } else { Value::Author(part.id) };
                let reason = library.part_error(cat, part.id).or(binding_fault);
                option(format!("{} #{}", part.name, part.id), value, selected == Some(part.id), reason.map(str::to_owned))
            }).collect()
        }
        _ => Vec::new(),
    }
}

fn apply_choice(state: &mut EditorState, app: &mut App, entity: Entity, value: Value) {
    if let Value::Request(part) = value {
        if let Some(member) = author_member(app, entity) { let _ = queue_request(state, app, member.group_root_id, member.category_id, part); }
        return;
    }
    if state.is_playing { return; }
    let mut next = draft(state, app, entity);
    match value {
        Value::Library(binding) => {
            if app.world.get::<SharedSpriteSkeleton2D>(entity) == Some(&binding) { return; }
            if state.commit_tx(app, TransactionBatch { label: "Set Shared Sprite Skeleton Library".into(),
                ops: vec![SceneOp::SetSharedSpriteSkeleton2D { entity_bits: entity.to_bits(), value: Some(binding) }] }).is_some() {
                state.skin2d.swap.add_root = None;
                crate::timeline_2d_actions::refresh_diagnostics(state, app);
            }
            return;
        }
        Value::Independent => {
            state.skin2d.swap.draft = None;
            if let Some(mut skin) = app.world.get::<SpriteSkin2D>(entity).cloned() && skin.shared_member.take().is_some() {
                actions::set_skin(state, app, entity, Some(skin), "Bind Independent Sprite Rig");
            }
            return;
        }
        Value::Shared => {
            if is_shared(state, app, entity) { return; }
            state.skin2d.swap.draft = Some(next);
            return;
        }
        Value::Root(root) => { if next.root != Some(root) { next.root = Some(root); next.category = None; } }
        Value::Category(category) => next.category = Some(category),
        Value::Author(part_id) => {
            let Some((root, category_id)) = next.root.zip(next.category) else { return; };
            let Some(mut skin) = app.world.get::<SpriteSkin2D>(entity).cloned() else { return; };
            if me_scene::scene_record_id(&app.world, root).is_none() { me_scene::capture_scene_document(&mut app.world, "Shared Sprite binding"); }
            let binding = SpritePartMember2D { group_root_id: stable_id(app, root), category_id, part_id };
            if skin.shared_member != Some(binding) || skin.rig_guid.is_some() || !skin.rig_path.is_empty() {
                skin.rig_guid = None;
                skin.rig_path.clear();
                skin.shared_member = Some(binding);
                actions::set_skin(state, app, entity, Some(skin), "Set Shared Sprite Part");
            }
            state.skin2d.swap.draft = None;
            return;
        }
        Value::Request(_) => unreachable!(),
    }
    state.skin2d.swap.draft = Some(next);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if picker::command(id, state, app) { return true; }
    if tab_control(id) {
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_controls.focus = Some(id.to_owned());
    }
    if id == FOLD {
        if !state.canvas_fields_folded.remove(id) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if id == "AddComp_SharedSpriteSkeleton2D" {
        if !state.is_playing && let Some(entity) = state.inspected_entity() {
            state.skin2d.swap.add_root = Some(entity);
            state.canvas_fields_folded.remove(FOLD);
            state.focus_panel = FocusPanel::Inspector;
            state.canvas_controls.focus = Some(LIBRARY.to_owned());
        }
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false; };
    if is_picker(id) {
        state.focus_panel = FocusPanel::Inspector;
        picker::open(state, app, id, entity);
        return true;
    }
    if id == SELECT_ROOT || id.starts_with(SELECT_MEMBER) {
        let target = if id == SELECT_ROOT { draft(state, app, entity).root } else {
            id.strip_prefix(SELECT_MEMBER).and_then(|bits| bits.parse().ok()).and_then(Entity::try_from_bits)
                .filter(|&e| author_member(app, e).is_some_and(|m| m.group_root_id == stable_id(app, entity)))
        };
        if let Some(target) = target {
            state.skin2d.inspect_asset = false;
            state.select_entity(Some(target), app);
        }
        return true;
    }
    if matches!(id, LOCATE | INSPECT | INSPECT_MEMBER_LIBRARY | SKELETON) {
        let root = if id == INSPECT_MEMBER_LIBRARY { draft(state, app, entity).root } else { Some(entity) };
        if let Some(library) = root.and_then(|root| group_library(state, app, root)) {
            let path = if id == SKELETON { library.skeleton_path.clone() } else { Some(library.path.clone()) };
            if let Some(path) = path {
                if let Some(folder) = path.parent() { state.open_folder(folder.to_owned()); }
                state.open_dock_panel("project", "Project", &["console"]);
                crate::control_actions::inspect_asset(state, path);
                state.focus_panel = if id == LOCATE { FocusPanel::Project } else { FocusPanel::Inspector };
            }
        }
        return true;
    }
    false
}
