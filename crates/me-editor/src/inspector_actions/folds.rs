use crate::{
    inspector_graphic_effects::Kind,
    menu_engine::{MenuEntry, item_ex},
    state::{EditorState, FocusPanel, OpenMenu},
};
use me_app::App;
use me_base::FxHashMap;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};
use std::{cell::RefCell, sync::OnceLock};

const EXPAND: &str = "CompCtx_ExpandAll";
const COLLAPSE: &str = "CompCtx_CollapseAll";
const FOLDS_FILE: &str = "Library/EditorLayouts/inspector-folds.ron";
const MAX_FOLDS_BYTES: u64 = 16 * 1024;

fn canvas_fold_map() -> &'static FxHashMap<&'static str, &'static str> {
    static MAP: OnceLock<FxHashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| CANVAS_FOLDS.iter().copied().map(|id| (id, id)).collect())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fold {
    Transform,
    MeshFilter,
    Mesh,
    Material,
    SpotLight,
    DirectionalLight,
    PointLight,
    Camera,
    CameraFollow,
    VirtualCamera,
    RigidBody,
    Collider,
    AudioSource,
    AudioListener,
    Timeline,
    Animator,
    SkinnedMesh,
    Particle2d,
    Particle3d,
    Trail,
    Line,
    GraphicEffect(Kind),
    Canvas(&'static str),
    Script(u32),
}

// These top-level sections share canvas_fields_folded with nested preferences.
// Only component roots belong here, even if a subgroup is laid out as their sibling.
const CANVAS_FOLDS: &[&str] = &[
    crate::inspector_lod_group::HEADER,
    crate::inspector_decal::FOLD,
    crate::inspector_reflection_probe::FOLD,
    crate::inspector_post_process_volume::FOLD,
    "Fold_Rect",
    crate::inspector_2d::canvas_renderer::FOLD,
    "Fold_Sprite",
    "Fold_Canvas",
    "Fold_CanvasScaler",
    "Fold_UiImage",
    "Fold_UiText",
    "Fold_UiButton",
    "Fold_UiNavigation",
    "Fold_CanvasGroup",
    "Fold_UiMask",
    "Fold_SpriteMask2D",
    "Fold_UiRawImage",
    "Fold_SpriteShape2D",
    "Fold_SortingGroup",
    "Fold_UiVirtualList",
    "Fold_RectMask2D",
    "Fold_ScrollRect",
    "Fold_UiInputField",
    "Fold_UiSlider",
    "Fold_UiScrollbar",
    "Fold_UiToggle",
    "Fold_UiToggleGroup",
    "Fold_UiDropdown",
    "Fold_UiDragSource",
    "Fold_UiDropZone",
    "Fold_EventTrigger",
    "Fold_LayoutElement",
    "Fold_LayoutGroup",
    "Fold_ContentSizeFitter",
    "Fold_AspectRatioFitter",
    "Fold_AnimPlayer2D",
    "Fold_Light2D",
    "Fold_ShadowCaster2D",
    "Fold_NavSurface3D",
    "Fold_NavAgent3D",
    "Fold_NavLink3D",
    "Fold_NavObstacle3D",
    "Fold_NetworkObject3D",
    "Fold_NetworkTransform3D",
    "Fold_Tilemap",
    "Fold_Grid2D",
    "Fold_TilemapCollider2D",
    "Fold_SkinSwapRoot",
    "Fold_SpriteSkin2D",
    "Fold_SpriteIk2D",
    "Fold_FixedJoint3D",
    "Fold_HingeJoint3D",
    "Fold_DistanceJoint3D",
    "Fold_SpringJoint3D",
    "Fold_PrismaticJoint3D",
    "Fold_ConfigurableJoint3D",
    crate::inspector_ragdoll_3d::FOLD,
    crate::inspector_components::physics_3d::advanced::FOLD,
    "Fold_P3Geometry",
    "P2FoldBody",
    "P2FoldCollider",
    "P2FoldComposite",
    "P2FoldFixedJoint",
    "P2FoldHingeJoint",
    "P2FoldDistanceJoint",
    "P2FoldSpringJoint",
    "P2FoldPrismaticJoint",
    "P2FoldOneWay",
    "P2FoldAreaForce",
    "P2FoldSurfaceEffector",
    "P2FoldConstantForce",
    "P2FoldBuoyancyEffector",
    "P2FoldRelativeJoint",
];

impl Fold {
    fn from_header(name: &str) -> Option<Self> {
        Some(match name {
            "Fold_Transform" => Self::Transform,
            "Fold_MeshFilter" => Self::MeshFilter,
            "Fold_Mesh" => Self::Mesh,
            "Fold_Material" => Self::Material,
            "Fold_SpotLight" => Self::SpotLight,
            "Fold_DirLight" => Self::DirectionalLight,
            "Fold_PointLight" => Self::PointLight,
            "Fold_Camera" => Self::Camera,
            "Fold_CameraFollow2D" => Self::CameraFollow,
            "Virtual2D_Fold" => Self::VirtualCamera,
            "Fold_RigidBody" => Self::RigidBody,
            "Fold_Collider" => Self::Collider,
            "Fold_Audio" => Self::AudioSource,
            "Fold_AudioLst" => Self::AudioListener,
            "Fold_Timeline" => Self::Timeline,
            "Fold_Animator" => Self::Animator,
            "Fold_SkinnedMesh3D" => Self::SkinnedMesh,
            "Particle2DFoldComponent" => Self::Particle2d,
            "Particle3DFoldComponent" => Self::Particle3d,
            "Fold_Trail2D" => Self::Trail,
            "Line2DFold" => Self::Line,
            "Fold_UiShadow" => Self::GraphicEffect(Kind::Shadow),
            "Fold_UiOutline" => Self::GraphicEffect(Kind::Outline),
            _ => {
                if let Some(slot) = name.strip_prefix("Fold_Script_") {
                    Self::Script(slot.parse().ok()?)
                } else if name.starts_with("Fold_")
                    || name.starts_with("P2Fold")
                    || name == crate::inspector_lod_group::HEADER
                {
                    Self::Canvas(*canvas_fold_map().get(name)?)
                } else {
                    return None;
                }
            }
        })
    }

    fn set(self, state: &mut EditorState, owner: Entity, collapsed: bool) {
        match self {
            Self::Transform => state.fold_transform = collapsed,
            Self::MeshFilter => state.fold_mesh_filter = collapsed,
            Self::Mesh => state.fold_mesh = collapsed,
            Self::Material => state.fold_material = collapsed,
            Self::SpotLight => state.fold_light = collapsed,
            Self::DirectionalLight => state.fold_directional_light = collapsed,
            Self::PointLight => state.fold_point_light = collapsed,
            Self::Camera => state.fold_camera = collapsed,
            Self::CameraFollow => set_member(
                &mut state.camera_follow.folded,
                crate::inspector_camera_follow_2d::FOLD,
                collapsed,
            ),
            Self::VirtualCamera => crate::inspector_virtual_camera_2d::set_folded(state, owner, collapsed),
            Self::RigidBody => state.fold_rigidbody = collapsed,
            Self::Collider => state.fold_collider = collapsed,
            Self::AudioSource => state.fold_audio = collapsed,
            Self::AudioListener => state.audio.fold_listener = collapsed,
            Self::Timeline => state.fold_timeline = collapsed,
            Self::Animator => state.fold_animator = collapsed,
            Self::SkinnedMesh => state.skin_ui.folded = collapsed,
            Self::Particle2d => state.particle_inspector.set_component_open(!collapsed),
            Self::Particle3d => state.particle_3d_inspector.folds[0] = !collapsed,
            Self::Trail => state.trail_inspector.collapsed = collapsed,
            Self::Line => state.line_renderer_2d.collapsed_for = collapsed.then_some(owner),
            Self::GraphicEffect(kind) => state.graphic_effects.collapsed[kind as usize] = collapsed,
            Self::Canvas(id) => set_member(&mut state.canvas_fields_folded, id, collapsed),
            Self::Script(slot) => {
                set_member(&mut state.script_ui.folded_slots, (owner, slot), collapsed)
            }
        }
    }
}

fn set_member<T: std::hash::Hash + Eq>(
    set: &mut std::collections::HashSet<T>,
    key: T,
    set_key: bool,
) {
    if set_key {
        set.insert(key);
    } else {
        set.remove(&key);
    }
}

#[derive(Default)]
struct Published {
    targets: Vec<Entity>,
    sections: Vec<Fold>,
}

#[derive(Default)]
pub(crate) struct State {
    layout: RefCell<Published>,
    pub(crate) menu_targets: Option<Box<[Entity]>>,
}

impl State {
    pub(crate) fn clear_layout(&self) {
        let mut layout = self.layout.borrow_mut();
        layout.targets.clear();
        layout.sections.clear();
    }

    pub(crate) fn publish(&self, tree: &UiTree, content: UiNodeId, targets: &[Entity]) {
        let mut layout = self.layout.borrow_mut();
        layout.targets.extend_from_slice(targets);
        collect(tree, content, &mut layout.sections);
    }
}

fn collect(tree: &UiTree, parent: UiNodeId, sections: &mut Vec<Fold>) {
    let Some(parent) = tree.get(parent) else {
        return;
    };
    for &id in &parent.children {
        let Some(node) = tree.get(id) else {
            continue;
        };
        if let Some(fold) = Fold::from_header(&node.name) {
            sections.push(fold);
        } else if matches!(
            node.name.as_str(),
            "ScriptComponents"
                | "CameraFollowHeader"
                | "VirtualCamera2D_Section"
                | "SkinSwapRootCard"
                | "Skin2dComponent"
                | "SpriteIk2D"
                | "P2BuoyancyHeader"
                | "Fold_UiShadow::Section"
                | "Fold_UiShadow::Header"
                | "Fold_UiOutline::Section"
                | "Fold_UiOutline::Header"
        ) {
            collect(tree, id, sections);
        }
    }
}

pub(crate) fn begin_menu(state: &mut EditorState) {
    state.inspector_folds.menu_targets = Some(state.inspected_entities().into());
}

fn valid_owner(state: &EditorState, app: &App) -> Option<Entity> {
    let owner = state.active_inspected_entity()?;
    if state.audio.deferred.is_some()
        || crate::inspector_panel::asset_lock::selected_preview(state).is_some()
        || state.inspected_entities().iter().any(|&e| app.world.get_entity(e).is_err())
    {
        return None;
    }
    let layout = state.inspector_folds.layout.borrow();
    (layout.targets == state.inspected_entities() && !layout.sections.is_empty()).then_some(owner)
}

fn menu_owner(state: &EditorState, app: &App) -> Option<Entity> {
    if state.inspector_folds.menu_targets.as_deref() != Some(state.inspected_entities()) { return None; }
    valid_owner(state, app)
}

pub(crate) fn right_click(state: &mut EditorState, app: &App, header: &str) -> bool {
    let (Some(_), Some(fold)) = (valid_owner(state, app), Fold::from_header(header)) else {
        return false;
    };
    if !state
        .inspector_folds
        .layout
        .borrow()
        .sections
        .contains(&fold)
    {
        return false;
    }
    state.focus_panel = FocusPanel::Inspector;
    state.context_anchor_id.clear();
    state.menu_navigation.reset();
    begin_menu(state);
    state.open_menu = OpenMenu::InspectorFolds;
    true
}

pub(crate) fn entries(state: &EditorState, app: &App) -> [MenuEntry; 2] {
    let enabled = menu_owner(state, app).is_some();
    [
        item_ex(
            EXPAND,
            Some(ic::CHEVRON_DOWN),
            "Expand All Components",
            "",
            enabled,
            false,
        ),
        item_ex(
            COLLAPSE,
            Some(ic::CHEVRON_RIGHT),
            "Collapse All Components",
            "",
            enabled,
            false,
        ),
    ]
}

pub(crate) fn is_command(id: &str) -> bool {
    matches!(id, EXPAND | COLLAPSE)
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) -> bool {
    if !is_command(id) {
        return false;
    }
    let open = matches!(
        state.open_menu,
        OpenMenu::InspectorFolds | OpenMenu::CompContext
    ) || state.open_menu == OpenMenu::CanvasPicker
        && state.canvas_picker.as_deref() == Some(crate::inspector_lod_group::MENU);
    if !open {
        return true;
    }
    let owner = menu_owner(state, app);
    state.close_menus();
    if let Some(owner) = owner {
        let sections = state.inspector_folds.layout.get_mut().sections.clone();
        for fold in sections {
            fold.set(state, owner, id == COLLAPSE);
        }
        save_folds(state);
        state.inspector_pro.bump_fold();
    }
    true
}

pub(crate) fn save_folds(state: &EditorState) {
    let mut keys: Vec<&str> = Vec::new();
    for (name, collapsed) in [
        ("Fold_Transform", state.fold_transform),
        ("Fold_MeshFilter", state.fold_mesh_filter),
        ("Fold_Mesh", state.fold_mesh),
        ("Fold_Material", state.fold_material),
        ("Fold_SpotLight", state.fold_light),
        ("Fold_DirLight", state.fold_directional_light),
        ("Fold_PointLight", state.fold_point_light),
        ("Fold_Camera", state.fold_camera),
        ("Fold_RigidBody", state.fold_rigidbody),
        ("Fold_Collider", state.fold_collider),
        ("Fold_Audio", state.fold_audio),
        ("Fold_AudioLst", state.audio.fold_listener),
        ("Fold_Timeline", state.fold_timeline),
        ("Fold_Animator", state.fold_animator),
        ("Fold_SkinnedMesh3D", state.skin_ui.folded),
        ("Fold_Trail2D", state.trail_inspector.collapsed),
        ("Fold_UiShadow", state.graphic_effects.collapsed[Kind::Shadow as usize]),
        ("Fold_UiOutline", state.graphic_effects.collapsed[Kind::Outline as usize]),
    ] {
        if collapsed { keys.push(name); }
    }
    let map = canvas_fold_map();
    for &key in &state.canvas_fields_folded {
        if map.contains_key(key) {
            keys.push(key);
        }
    }
    keys.sort_unstable();
    keys.dedup();
    if let Ok(text) = ron::to_string(&keys) {
        #[cfg(test)]
        if let Ok(repo) = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()
            && state.project_root.canonicalize().ok().as_ref() == Some(&repo)
        {
            return;
        }
        let _ = crate::state::layout_file::write(&state.project_root, FOLDS_FILE, &text);
    }
}

pub(crate) fn load_folds(state: &mut EditorState) {
    let Ok(text) = crate::state::layout_file::read(&state.project_root, FOLDS_FILE, MAX_FOLDS_BYTES) else {
        return;
    };
    let Ok(keys) = ron::from_str::<Vec<String>>(&text) else {
        return;
    };
    state.fold_transform = false;
    state.fold_mesh_filter = false;
    state.fold_mesh = false;
    state.fold_material = false;
    state.fold_light = false;
    state.fold_directional_light = false;
    state.fold_point_light = false;
    state.fold_camera = false;
    state.fold_rigidbody = false;
    state.fold_collider = false;
    state.fold_audio = false;
    state.audio.fold_listener = false;
    state.fold_timeline = false;
    state.fold_animator = false;
    state.skin_ui.folded = false;
    state.trail_inspector.collapsed = false;
    state.graphic_effects.collapsed[Kind::Shadow as usize] = false;
    state.graphic_effects.collapsed[Kind::Outline as usize] = false;
    let map = canvas_fold_map();
    state.canvas_fields_folded.retain(|key| !map.contains_key(key));
    for key in keys {
        match key.as_str() {
            "Fold_Transform" => state.fold_transform = true,
            "Fold_MeshFilter" => state.fold_mesh_filter = true,
            "Fold_Mesh" => state.fold_mesh = true,
            "Fold_Material" => state.fold_material = true,
            "Fold_SpotLight" => state.fold_light = true,
            "Fold_DirLight" => state.fold_directional_light = true,
            "Fold_PointLight" => state.fold_point_light = true,
            "Fold_Camera" => state.fold_camera = true,
            "Fold_RigidBody" => state.fold_rigidbody = true,
            "Fold_Collider" => state.fold_collider = true,
            "Fold_Audio" => state.fold_audio = true,
            "Fold_AudioLst" => state.audio.fold_listener = true,
            "Fold_Timeline" => state.fold_timeline = true,
            "Fold_Animator" => state.fold_animator = true,
            "Fold_SkinnedMesh3D" => state.skin_ui.folded = true,
            "Fold_Trail2D" => state.trail_inspector.collapsed = true,
            "Fold_UiShadow" => state.graphic_effects.collapsed[Kind::Shadow as usize] = true,
            "Fold_UiOutline" => state.graphic_effects.collapsed[Kind::Outline as usize] = true,
            other => {
                if let Some(&static_key) = map.get(other) {
                    state.canvas_fields_folded.insert(static_key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod persistence_tests {
    use super::*;

    #[test]
    fn canvas_fold_map_provides_o1_lookup_for_all_entries() {
        let map = canvas_fold_map();
        assert_eq!(map.len(), CANVAS_FOLDS.len());
        for &id in CANVAS_FOLDS {
            assert_eq!(map.get(id).copied(), Some(id));
            assert!(matches!(Fold::from_header(id), Some(Fold::Canvas(found)) if found == id));
        }
        assert!(map.get("Fold_DoesNotExist").is_none());
        assert!(Fold::from_header("Fold_DoesNotExist").is_none());
    }

    #[test]
    fn save_and_load_folds_roundtrip_with_safe_fallbacks() {
        let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/folds-persist");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let mut state = EditorState::for_project(stage.path().into(), stage.path().into());
        // Missing file silently preserves defaults.
        load_folds(&mut state);
        assert!(!state.fold_camera);

        state.fold_camera = true;
        state.fold_transform = true;
        state.canvas_fields_folded.insert("Fold_UiImage");
        state.canvas_fields_folded.insert("Fold_Rect");
        save_folds(&state);

        let mut restored = EditorState::for_project(stage.path().into(), stage.path().into());
        load_folds(&mut restored);
        assert!(restored.fold_camera && restored.fold_transform);
        assert!(restored.canvas_fields_folded.contains("Fold_UiImage"));
        assert!(restored.canvas_fields_folded.contains("Fold_Rect"));
        assert!(restored.canvas_fields_folded.contains("Fold_RectAnchors"));

        // Corrupt file falls back silently without clobbering current state.
        crate::state::layout_file::write(&state.project_root, FOLDS_FILE, "(corrupt").unwrap();
        load_folds(&mut restored);
        assert!(restored.fold_camera);

        // Oversized file (>16 KiB) falls back silently.
        let huge = format!("[{}]", vec!["\"Fold_Rect\""; 2000].join(","));
        assert!(huge.len() as u64 > MAX_FOLDS_BYTES);
        crate::state::layout_file::write(&state.project_root, FOLDS_FILE, &huge).unwrap();
        load_folds(&mut restored);
        assert!(restored.fold_camera);
    }
}
