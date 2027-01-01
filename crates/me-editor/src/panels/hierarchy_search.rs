//! Hierarchy text and component filters. The icon is only a presentation choice.

use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_ecs::{Entity, LocalTransform, Or, With, Without, World, bevy_ecs::component::ComponentId};
use me_ecs::tilemap::{Grid2D, Tilemap};
use me_scene::{SceneName, TransientSceneEntity};
use winit::keyboard::KeyCode;

pub(super) type SceneEntities = (Or<(With<LocalTransform>, With<Tilemap>)>, Without<TransientSceneEntity>);

pub(super) fn entity_name(world: &World, e: Entity) -> String {
    world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()))
}

pub(crate) fn entities(app: &mut App, state: &EditorState) -> Vec<Entity> {
    if let Some(hits) = crate::asset_db::scene_refs::entities(app, state) { return hits; }
    let raw = state.hierarchy_search.trim();
    let mut query = app.world.query_filtered::<Entity, SceneEntities>();
    if raw.is_empty() { return query.iter(&app.world).collect(); }

    let (name, types) = parse_filter(&app.world, raw);
    let mut hits: Vec<_> = query.iter(&app.world).filter(|&entity| matches_filter(&app.world, entity, &name, &types)).collect();
    hits.sort_unstable_by_key(|entity| entity.index());
    hits
}

fn parse_filter(world: &World, raw: &str) -> (String, Vec<Filter>) {
    let lower = raw.to_lowercase();
    let mut types = Vec::new();
    let mut words = Vec::new();
    for token in lower.split_whitespace() {
        if let Some(ty) = token.strip_prefix("t:") {
            if !ty.is_empty() { types.push(Filter::new(world, ty)); }
        } else {
            words.push(token);
        }
    }
    (words.join(" "), types)
}

fn matches_filter(world: &World, entity: Entity, name: &str, types: &[Filter]) -> bool {
    types.iter().all(|ty| ty.matches(world, entity))
        && (name.is_empty() || entity_name(world, entity).to_lowercase().contains(name))
}

pub(crate) fn first_child(app: &App, state: &EditorState) -> Option<Entity> {
    let selected = state.selected?;
    let raw = state.hierarchy_search.trim();
    let world = &app.world;
    if let Some(hits) = crate::asset_db::scene_refs::entities(app, state) {
        return hits.into_iter().find(|&entity|
            world.get::<me_ecs::ParentEntity>(entity).is_some_and(|parent| parent.0 == selected));
    }
    let children = crate::canvas_ops::siblings(world, Some(selected));
    if raw.is_empty() { return children.first().copied(); }
    let (name, types) = parse_filter(world, raw);
    children.into_iter().filter(|&entity| matches_filter(world, entity, &name, &types))
        .min_by_key(|entity| entity.index())
}

enum Filter {
    Components(Vec<ComponentId>),
    Empty(Vec<ComponentId>),
    Camera2D,
    Localized { missing: bool },
    Script,
}

impl Filter {
    fn new(world: &World, ty: &str) -> Self {
        match ty {
            "camera2d" => return Self::Camera2D,
            "loc" | "missingloc" => return Self::Localized { missing: ty == "missingloc" },
            "script" | "scriptcomponents" => return Self::Script,
            _ => {}
        }

        // Resolve aliases just once per query, including in builds without ECS debug names.
        // An unregistered component cannot occur in this world. Never register one to search.
        let mut ids = Vec::new();
        let empty = ty == "empty";
        macro_rules! component {
            ($name:ident $(, $alias:literal)*) => {
                if (empty || ty.eq_ignore_ascii_case(stringify!($name)) $(|| ty == $alias)*)
                    && let Some(id) = world.component_id::<$name>()
                {
                    ids.push(id);
                }
            };
        }
        // The base transform and scene bookkeeping do not make an empty GameObject nonempty.
        if !empty { component!(LocalTransform, "transform"); }
        component!(Tilemap, "renderer", "tilemaprenderer");
        component!(Grid2D, "grid");
        {
            use me_render::*;
            component!(Camera3D, "camera");
            component!(CameraStack2D);
            component!(CameraFollow2D);
            component!(CameraTargetTexture);
            component!(VirtualCamera2D);
            component!(VirtualCameraRig2D);
            component!(DirectionalLight, "directional", "light");
            component!(PointLight, "point", "light");
            component!(SpotLight, "spot", "light");
            component!(Light2D, "light");
            component!(ShadowCaster2D, "shadow", "caster2d");
            component!(MeshRenderer, "mesh", "renderer");
            component!(SkinnedMesh3D, "skinnedmeshrenderer", "mesh", "renderer");
            component!(SpriteRenderer, "sprite", "renderer");
            component!(SpriteShape2D, "shape", "spriteshape", "renderer");
            component!(SpriteMask2D, "spritemask");
            component!(SpriteSkin2D, "spriteskin");
            component!(SharedSpriteSkeleton2D);
            component!(SpriteIk2D);
            component!(SortingGroup, "group2d");
            component!(LodGroup);
            component!(LineRenderer2D, "linerenderer", "renderer");
            component!(TrailRenderer2D, "trailrenderer", "renderer");
            component!(Terrain3D, "terrain");
            component!(BakedLightmap3D, "lightmap", "bakedlightmap");
        }
        {
            use me_scene::*;
            component!(PrefabInstanceNode, "prefab");
            component!(AnimationPlayer2D, "animation", "animator");
            component!(NavMeshSurface3D, "navmeshsurface");
            component!(NavMeshLink3D, "navmeshlink");
            component!(NavMeshObstacle3D, "navmeshobstacle");
            component!(NavAgent3D, "navmeshagent");
            component!(RectTransform, "rect", "ui");
            component!(UiCanvas, "canvas", "ui");
            component!(CanvasScaler, "ui");
            component!(CanvasGroup, "uicanvasgroup", "ui");
            component!(UiImage, "image", "ui");
            component!(UiRawImage, "rawimage", "ui");
            component!(UiText, "text", "ui");
            component!(UiTextLinks, "textlinks", "ui");
            component!(UiShadow, "shadow", "ui");
            component!(UiOutline, "outline", "ui");
            component!(UiButton, "button", "ui");
            component!(UiMask, "mask", "ui");
            component!(RectMask2D, "rectmask", "mask", "ui");
            component!(ScrollRect, "ui");
            component!(UiScrollbar, "scrollbar", "ui");
            component!(UiInputField, "inputfield", "ui");
            component!(UiSlider, "slider", "ui");
            component!(UiToggle, "toggle", "ui");
            component!(UiToggleGroup, "togglegroup", "ui");
            component!(UiDropdown, "dropdown", "ui");
            component!(UiNavigation, "navigation", "ui");
            component!(UiEventTrigger, "eventtrigger", "ui");
            component!(UiDragSource, "dragsource", "ui");
            component!(UiDropZone, "dropzone", "ui");
            component!(UiVirtualList, "virtuallist", "ui");
            component!(UiLayoutGroup, "layoutgroup", "ui");
            component!(UiLayoutElement, "layoutelement", "ui");
            component!(ContentSizeFitter, "ui");
            component!(AspectRatioFitter, "ui");
            component!(LocalizedTextBinding, "ui");
        }
        {
            use me_physics::*;
            component!(RigidBody2D, "rigidbody", "physics");
            component!(RigidBody3D, "rigidbody", "physics");
            component!(Collider2D, "collider", "physics");
            component!(Collider3D, "collider", "physics");
            component!(CompositeCollider2D, "collider", "physics");
            component!(CompositeMember2D, "physics");
            component!(TilemapCollider2D, "collider", "physics");
            component!(HingeJoint2D, "joint", "physics");
            component!(HingeJoint3D, "joint", "physics");
            component!(FixedJoint2D, "joint", "physics");
            component!(FixedJoint3D, "joint", "physics");
            component!(DistanceJoint2D, "joint", "physics");
            component!(DistanceJoint3D, "joint", "physics");
            component!(SpringJoint2D, "joint", "physics");
            component!(SpringJoint3D, "joint", "physics");
            component!(PrismaticJoint2D, "joint", "physics");
            component!(PrismaticJoint3D, "joint", "physics");
            component!(ConfigurableJoint3D, "joint", "physics");
            component!(RelativeJoint2D, "joint", "physics");
            component!(AreaDirectionalForce2D, "physics");
            component!(BuoyancyEffector2D, "physics");
            component!(ConstantForce2D, "physics");
            component!(OneWayPlatform2D, "physics");
            component!(SurfaceEffector2D, "physics");
        }
        use me_anim::{AnimatorController, TimelinePlayer};
        use me_audio::{AudioListener, AudioSource};
        use me_vfx::{ParticleSystem2D, ParticleSystem3D};
        component!(TimelinePlayer, "timeline", "animation");
        component!(AnimatorController, "animator", "animation");
        component!(AudioSource, "audio");
        component!(AudioListener, "audio");
        component!(ParticleSystem2D, "particle", "particlesystem", "renderer");
        component!(ParticleSystem3D, "particle", "particlesystem", "renderer");
        if empty { Self::Empty(ids) } else { Self::Components(ids) }
    }

    fn matches(&self, world: &World, e: Entity) -> bool {
        match self {
            Self::Components(ids) | Self::Empty(ids) => {
                let entity = world.entity(e);
                let found = ids.iter().any(|&id| entity.contains_id(id));
                if matches!(self, Self::Empty(_)) { !found && !Self::Script.matches(world, e) } else { found }
            }
            Self::Camera2D => world.get::<me_render::Camera3D>(e)
                .is_some_and(|cam| cam.projection == me_render::CameraProjection::Orthographic),
            Self::Localized { missing } => crate::localization_ui::badge_state(world, e)
                .is_some_and(|status| !missing || status != 0),
            Self::Script => world.get::<me_script::model::ScriptComponents>(e).is_some_and(|scripts| !scripts.slots.is_empty()),
        }
    }
}

pub(crate) fn reset_scroll(state: &mut EditorState) {
    state.hier_scroll = 0.0;
    state.script_ui.hierarchy_scroll.set(None);
    state.script_ui.reveal_hierarchy.set(None);
}

pub(crate) fn clear(state: &mut EditorState) {
    crate::asset_db::scene_refs::clear(state);
    state.hierarchy_search.clear();
    state.ime_preedit.clear();
    state.focused_input = FocusedInput::None;
    state.focus_panel = FocusPanel::Hierarchy;
    reset_scroll(state);
}

pub(crate) fn navigate(state: &mut EditorState, app: &mut App, key: KeyCode) {
    let confirm = matches!(key, KeyCode::Enter | KeyCode::NumpadEnter);
    if state.hierarchy_search.trim().is_empty() {
        if confirm { state.focused_input = FocusedInput::None; }
        else { state.step_hierarchy_selection(if key == KeyCode::ArrowUp { -1 } else { 1 }, app); }
        return;
    }
    // Text, IME commit and Enter may all arrive before the next layout publishes its row order.
    let hits = entities(app, state);
    if hits.is_empty() { return; }
    let current = hits.iter().position(|&e| Some(e) == state.selected);
    let last = hits.len() - 1;
    let next = match key {
        KeyCode::ArrowUp => current.map_or(last, |i| i.saturating_sub(1)),
        KeyCode::ArrowDown => current.map_or(0, |i| (i + 1).min(last)),
        _ => current.unwrap_or(0),
    };
    crate::state::audio::actions::select(state, app, Some(hits[next]), FocusPanel::Hierarchy);
    if confirm { state.focused_input = FocusedInput::None; }
}
