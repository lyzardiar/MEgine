
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, WorldTransform};
use me_render::{Camera3D, DirectionalLight, PointLight, SpotLight};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

#[derive(Clone, Copy)]
pub(crate) struct Visibility {
    cameras: bool,
    pub(super) lights_3d: bool,
    pub(crate) lights_2d: bool,
    audio: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self { cameras: true, lights_3d: true, lights_2d: true, audio: true }
    }
}

pub(crate) fn cameras(state: &EditorState) -> bool { state.show_gizmos && state.scene_gizmo_types.cameras }
pub(crate) fn audio(state: &EditorState) -> bool { state.show_gizmos && state.scene_gizmo_types.audio }

pub(crate) fn entries(state: &EditorState) -> Vec<MenuEntry> {
    let settings = state.scene_gizmo_types;
    vec![
        item_ex("SceneGizmoCameras", Some(ic::VIDEO), "Cameras", "", true, settings.cameras),
        item_ex("SceneGizmoLights3d", Some(ic::SUN), "3D Lights", "", true, settings.lights_3d),
        item_ex("SceneGizmoLights2d", Some(ic::LIGHTBULB), "2D Lights", "", true, settings.lights_2d),
        item_ex("SceneGizmoAudio", Some(ic::MUSIC), "Audio", "", true, settings.audio),
    ]
}

pub(crate) fn toggle(state: &mut EditorState, name: &str) -> bool {
    let settings = &mut state.scene_gizmo_types;
    let value = match name {
        "SceneGizmoCameras" => &mut settings.cameras,
        "SceneGizmoLights3d" => &mut settings.lights_3d,
        "SceneGizmoLights2d" => &mut settings.lights_2d,
        "SceneGizmoAudio" => &mut settings.audio,
        _ => return false,
    };
    *value = !*value;
    true
}

const SIZE: f32 = 16.0;

struct Marker {
    entity: Entity,
    center: Vec2,
    glyph: char,
    color: [f32; 4],
}

// The press path iterates the same clipped markers as painting and uses their draw order.
fn markers<'a>(app: &'a App, state: &'a EditorState, size: Vec2) -> impl Iterator<Item = Marker> + 'a {
    let show_camera = cameras(state);
    let show_light = state.show_gizmos && state.scene_gizmo_types.lights_3d;
    let visible = (show_camera || show_light) && size.min_element() >= SIZE && !state.tools.frame_dbg.frozen(0)
        && state.tile_brush.mode().is_none();
    let camera = state.build_scene_camera(size.x / size.y.max(1.0));
    let matrix = camera.proj * camera.view;
    let world = &app.world;
    let camera_id = world.component_id::<Camera3D>();
    let light_ids = [world.component_id::<DirectionalLight>(), world.component_id::<PointLight>(), world.component_id::<SpotLight>()];
    world.archetypes().iter().filter(move |archetype| {
        visible && (show_camera && camera_id.is_some_and(|id| archetype.contains(id))
            || show_light && light_ids.into_iter().flatten().any(|id| archetype.contains(id)))
    }).flat_map(move |archetype| archetype.entities().iter().filter_map(move |row| {
        let entity = row.id();
        if !state.scene_pickable(entity) || !EditorState::is_entity_active(app, entity)
            || world.get::<me_scene::TransientSceneEntity>(entity).is_some() { return None; }
        let transform = world.get::<WorldTransform>(entity)?;
        let clip = matrix * transform.translation().extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) { return None; }
        let ndc = clip.truncate() / clip.w;
        let center = (Vec2::new(ndc.x, -ndc.y) + Vec2::ONE) * size * 0.5;
        let camera = show_camera && world.get::<Camera3D>(entity).is_some();
        let light = show_light && (world.get::<DirectionalLight>(entity).is_some()
            || world.get::<PointLight>(entity).is_some() || world.get::<SpotLight>(entity).is_some());
        Some((entity, center, camera, light))
    })).flat_map(move |(entity, anchor, camera, light)| {
        let marker = |offset, glyph, color| Marker { entity, center: anchor + Vec2::new(offset, 0.0), glyph, color };
        [
            camera.then(|| marker(-11.0, ic::VIDEO, pk::IC_CAMERA)),
            light.then(|| marker(11.0, ic::LIGHTBULB, pk::IC_LIGHT)),
        ].into_iter().flatten().filter(move |marker| {
            let margin = Vec2::splat(SIZE * 0.5);
            marker.center.cmpge(margin).all() && marker.center.cmple(size - margin).all()
        })
    })
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    if !matches!(tree.get(parent).map(|node| &node.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    for marker in markers(app, state, Vec2::from_array(size)) {
        let key = if marker.glyph == ic::VIDEO { "camera" } else { "light3d" };
        let icon = kit::icon(tree, format!("scene_view::{key}_marker::{}", marker.entity.to_bits()), marker.glyph, SIZE, marker.color);
        tree.set_style(icon, UiStyle {
            absolute_pos: Some((marker.center - Vec2::splat(SIZE * 0.5)).to_array()),
            width: Some(SIZE), height: Some(SIZE), overlay: true, hit_test_transparent: true,
            ..tree.get(icon).unwrap().style
        });
        tree.add_child(parent, icon);
    }
}

pub(crate) fn pick(app: &App, state: &EditorState, point: [f32; 2], rect: UiRect) -> Option<Entity> {
    if !rect.contains(point[0], point[1]) { return None; }
    let cursor = Vec2::from_array(point) - Vec2::new(rect.x, rect.y);
    markers(app, state, Vec2::new(rect.width, rect.height))
        .filter(|marker| (marker.center - cursor).abs().max_element() <= SIZE * 0.5)
        .last().map(|marker| marker.entity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controls::EditorInputController, controls_ctx::find_named_rect, state::OpenMenu};
    use me_base::Vec3;
    use me_ecs::LocalTransform;
    use me_render::MeshRenderer;
    use winit::event::{ElementState, MouseButton};

    fn center(rect: UiRect) -> [f32; 2] {
        [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
    }

    fn click(tree: &UiTree, point: [f32; 2], state: &mut EditorState, app: &mut App) {
        let mut input = EditorInputController::default();
        input.handle_cursor_moved(point[0], point[1], Some(tree), state, app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
    }

    fn pane(state: &EditorState, app: &mut App, width: f32, popover: bool) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, width, 480.0);
        tree.set_root(root);
        tree.compute_layout(width, 480.0);
        if popover {
            crate::menus::attach_active_popover(&mut tree, root, app, state, width, 480.0);
            tree.compute_layout(width, 480.0);
        }
        tree
    }

    #[test]
    fn scene_gizmo_marker_visibility_matches_paint_and_mouse_selection() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.scene_is_2d = false;
        state.cam_target = Vec3::ZERO;
        let camera = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Camera3D::default())).id();
        let light = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, PointLight::default())).id();
        let mesh = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, MeshRenderer::default())).id();
        app.tick_edit_only();

        let camera_id = format!("scene_view::camera_marker::{}", camera.to_bits());
        let light_id = format!("scene_view::light3d_marker::{}", light.to_bits());
        let tree = pane(&state, &mut app, 800.0, false);
        let camera_point = center(find_named_rect(&tree, &camera_id).unwrap());
        let light_point = center(find_named_rect(&tree, &light_id).unwrap());
        click(&tree, camera_point, &mut state, &mut app);
        assert_eq!(state.selected, Some(camera));

        state.select_entity(None, &app);
        assert!(toggle(&mut state, "SceneGizmoCameras"));
        let tree = pane(&state, &mut app, 800.0, false);
        assert!(find_named_rect(&tree, &camera_id).is_none());
        assert!(find_named_rect(&tree, &light_id).is_some());
        click(&tree, camera_point, &mut state, &mut app);
        assert_eq!(state.selected, Some(mesh), "the uncovered mesh receives the click");

        state.select_entity(None, &app);
        click(&tree, light_point, &mut state, &mut app);
        assert_eq!(state.selected, Some(light));
        state.locked_entities.insert(light.to_bits());
        let tree = pane(&state, &mut app, 800.0, false);
        assert!(find_named_rect(&tree, &light_id).is_none());
        let viewport = find_named_rect(&tree, "scene_view").unwrap();
        // The default Sun sits at the origin too. Locking the top marker
        // must expose that light, and locking both must release the hit.
        let sun = app.world.query::<(Entity, &me_scene::SceneName)>().iter(&app.world)
            .find(|(_, name)| name.0 == "Sun").unwrap().0;
        let sun_id = format!("scene_view::light3d_marker::{}", sun.to_bits());
        assert_eq!(center(find_named_rect(&tree, &sun_id).unwrap()), light_point);
        assert_eq!(pick(&app, &state, light_point, viewport), Some(sun));
        state.locked_entities.insert(sun.to_bits());
        let tree = pane(&state, &mut app, 800.0, false);
        assert!(find_named_rect(&tree, &sun_id).is_none());
        assert_eq!(pick(&app, &state, light_point, viewport), None);
    }

    #[test]
    fn scene_gizmo_types_menu_remains_clickable_in_the_stacked_toolbars() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        for two_d in [false, true] {
            state.scene_is_2d = two_d;
            let tree = pane(&state, &mut app, 260.0, false);
            for id in ["GizmoScaleBtn", "ToggleGizmosBtn", "SceneGizmoTypesBtn", "InspFocusBtn"] {
                let [x, y] = center(find_named_rect(&tree, id).unwrap());
                assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
            }
            let trigger = center(find_named_rect(&tree, "SceneGizmoTypesBtn").unwrap());
            click(&tree, trigger, &mut state, &mut app);
            assert_eq!(state.open_menu, OpenMenu::SceneGizmoTypes);
            let tree = pane(&state, &mut app, 260.0, true);
            let audio_check = center(find_named_rect(&tree, "SceneGizmoAudio").unwrap());
            let before = audio(&state);
            click(&tree, audio_check, &mut state, &mut app);
            assert_ne!(audio(&state), before);
            assert!(cameras(&state));
        }
    }

    #[test]
    fn scene_gizmo_2d_light_filter_preserves_preview_and_component_state() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        state.cam_target = Vec3::ZERO;
        let lamp = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, PointLight::default(),
            me_render::Light2D { kind: me_render::Light2DKind::Point, ..Default::default() })).id();
        state.selected = Some(lamp);
        let rect = UiRect { width: 240.0, height: 280.0, ..Default::default() };
        let marker = crate::lighting_2d_gizmos::pick_marker;
        assert_eq!(marker(&state, &app, center(rect), rect), Some(lamp));

        toggle(&mut state, "SceneGizmoLights2d");
        toggle(&mut state, "SceneGizmoLights3d");
        assert_eq!(marker(&state, &app, center(rect), rect), None);
        assert_eq!(state.scene_lighting_2d, EditorState::default().scene_lighting_2d);
        assert!(app.world.get::<me_render::Light2D>(lamp).unwrap().enabled);
    }
}
