
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::EditorState;
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, WorldTransform};
use me_render::{Camera3D, DirectionalLight, PointLight, SpotLight};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

#[derive(Clone)]
pub(crate) struct Visibility {
    cameras: bool,
    pub(super) lights_3d: bool,
    pub(crate) lights_2d: bool,
    audio: bool,
    overlays: std::cell::Cell<OverlayBounds>,
}

impl Default for Visibility {
    fn default() -> Self {
        Self { cameras: true, lights_3d: true, lights_2d: true, audio: true, overlays: Default::default() }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OverlayBounds {
    controls: [Option<UiRect>; 3],
    editing: Option<[Vec2; 4]>,
}

impl OverlayBounds {
    pub(crate) fn allows(&self, center: Vec2, size: f32) -> bool {
        let top_left = center - Vec2::splat(size * 0.5);
        let glyph = UiRect { x: top_left.x, y: top_left.y, width: size, height: size };
        if self.controls.iter().flatten().any(|rect| me_ui::rect_layout::intersect_rect(glyph, *rect).is_some()) {
            return false;
        }
        let Some(quad) = self.editing else { return true; };
        // Separating axes of the glyph and projected Rect. An axis-aligned
        // bounding box alone also hides markers far outside a rotated label.
        let local = quad.map(|point| point - center);
        let radius = size * 0.5 + 3.0; // include the resize handles
        let separated = |axis: Vec2| {
            let extent = radius * (axis.x.abs() + axis.y.abs());
            local.iter().all(|v| v.dot(axis) > extent) || local.iter().all(|v| v.dot(axis) < -extent)
        };
        separated(Vec2::X) || separated(Vec2::Y)
            || (0..4).any(|i| separated((quad[(i + 1) % 4] - quad[i]).perp()))
    }
}

impl Visibility {
    pub(crate) fn overlay_bounds(&self) -> OverlayBounds { self.overlays.get() }

    // These absolute controls use fixed sizes in viewport-local logical pixels.
    // The rail in compact layouts is outside the viewport and has no entries here.
    pub(crate) fn remember_overlays(&self, tree: &UiTree, controls: [Option<UiNodeId>; 3]) {
        let controls = controls.map(|control| {
            let style = &tree.get(control?)?.style;
            let [x, y] = style.absolute_pos?;
            Some(UiRect { x, y, width: style.width?, height: style.height? })
        });
        self.overlays.set(OverlayBounds { controls, editing: None });
    }

    // Set from the same CanvasFrame as the handles. Painting and picking
    // use the same geometry until the pane is rebuilt for the next frame.
    pub(crate) fn reserve_editing_rect(&self, points: [Option<Vec2>; 4]) {
        let [Some(a), Some(b), Some(c), Some(d)] = points else { return; };
        let quad = [a, b, c, d];
        if quad.iter().all(|p| p.is_finite()) {
            self.overlays.set(OverlayBounds { editing: Some(quad), ..self.overlays.get() });
        }
    }
}

pub(crate) fn cameras(state: &EditorState) -> bool { state.show_gizmos && state.scene_gizmo_types.cameras }
pub(crate) fn audio(state: &EditorState) -> bool { state.show_gizmos && state.scene_gizmo_types.audio }

pub(crate) fn entries(state: &EditorState) -> Vec<MenuEntry> {
    let settings = &state.scene_gizmo_types;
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
    let overlays = state.scene_gizmo_types.overlay_bounds();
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
                && overlays.allows(marker.center, SIZE)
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
    mod category_routes;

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
    fn scene_gizmo_marker_avoids_projected_input_and_reappears_after_deselect() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.cam_target = Vec3::ZERO;
        let camera = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, Camera3D::default())).id();
        let light = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, PointLight::default())).id();
        assert!(state.canvas_control_menu(&mut app, "Menu_CreateUiInputField"));
        let input = state.selected.unwrap();
        app.tick_edit_only();
        let ids = [format!("scene_view::camera_marker::{}", camera.to_bits()), format!("scene_view::light3d_marker::{}", light.to_bits())];
        let covered = pane(&state, &mut app, 940.0, false);
        let viewport = find_named_rect(&covered, "scene_view").unwrap();
        let mid = center(viewport);
        for (id, dx) in ids.iter().zip([-11.0, 11.0]) {
            assert!(find_named_rect(&covered, id).is_none(), "{id} covers the input");
            assert_eq!(pick(&app, &state, [mid[0] + dx, mid[1]], viewport), None);
        }
        state.select_entity(None, &app);
        let open = pane(&state, &mut app, 940.0, false);
        for id in &ids {
            let point = center(find_named_rect(&open, id).unwrap());
            assert!(pick(&app, &state, point, viewport).is_some());
        }
        state.select_entity(Some(input), &app);
        state.set_rect_tool(false);
        let open = pane(&state, &mut app, 940.0, false);
        assert!(ids.iter().all(|id| find_named_rect(&open, id).is_some()));
    }

    #[test]
    fn scene_gizmo_marker_keeps_free_space_outside_rotated_rect() {
        let bounds = Visibility::default();
        let corners = [[0., 50.], [50., 0.], [100., 50.], [50., 100.]];
        bounds.reserve_editing_rect(corners.map(|p| Some(Vec2::from_array(p))));
        let overlays = bounds.overlay_bounds();
        assert!(overlays.allows(Vec2::new(10., 10.), 12.));
        assert!(!overlays.allows(Vec2::new(20., 20.), 12.));
        assert!(!overlays.allows(Vec2::new(50., 50.), 12.));
        assert!(overlays.allows(Vec2::new(116., 50.), 12.));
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

    fn light_at(app: &mut App, state: &EditorState, viewport: UiRect, point: [f32; 2]) -> Entity {
        let camera = state.build_scene_camera(viewport.width / viewport.height);
        let anchor_x = point[0] - viewport.x - 11.0;
        let anchor_y = point[1] - viewport.y;
        let clip = me_base::Vec4::new(2.0 * anchor_x / viewport.width - 1.0,
            1.0 - 2.0 * anchor_y / viewport.height, 0.5, 1.0);
        let world = (camera.proj * camera.view).inverse() * clip;
        app.world.spawn((LocalTransform::from_translation(world.truncate() / world.w),
            WorldTransform::IDENTITY, PointLight::default())).id()
    }

    #[test]
    fn scene_gizmo_markers_respect_overlay_bounds_and_resize_for_paint_and_pick() {
        let marker = |entity: Entity| format!("scene_view::light3d_marker::{}", entity.to_bits());
        for two_d in [false, true] {
            let mut app = crate::build_editor_app(true);
            let mut state = EditorState::default();
            state.scene_is_2d = two_d;
            state.select_entity(None, &app);
            let wide = 1440.0;
            let tree = pane(&state, &mut app, wide, false);
            let viewport = find_named_rect(&tree, "scene_view").unwrap();
            let left = find_named_rect(&tree, "SceneToolsOverlay").unwrap();
            let right = find_named_rect(&tree, "SceneViewOverlay").unwrap();
            let button = center(find_named_rect(&tree, "ToggleGridBtn").unwrap());
            let left_point = center(find_named_rect(&tree, "GizmoMoveBtn").unwrap());
            let edge = [button[0], right.y + right.height + 4.0];
            let gap = [(left.x + left.width + right.x) * 0.5, button[1]];
            assert!(gap[0] - left.x - left.width > SIZE && right.x - gap[0] > SIZE);
            let mut hidden = vec![];
            for point in [left_point, button, edge] {
                hidden.push((light_at(&mut app, &state, viewport, point), point));
            }
            if !two_d {
                let axis = center(find_named_rect(&tree, "CamPreset_Iso").unwrap());
                hidden.push((light_at(&mut app, &state, viewport, axis), axis));
            }
            let light_2d = two_d.then(|| {
                let at = crate::rect_tool::world_at(&state, edge, viewport);
                app.world.spawn((LocalTransform::from_translation(at), WorldTransform::IDENTITY,
                    me_render::Light2D { kind: me_render::Light2DKind::Point, ..Default::default() })).id()
            });
            let free = light_at(&mut app, &state, viewport, gap);
            app.tick_edit_only();
            let tree = pane(&state, &mut app, wide, false);
            if let Some(lamp) = light_2d {
                assert!(!tree.iter().any(|(_, node)| node.name == "scene_view::light2d_icon"
                    && node.computed_rect.contains(edge[0], edge[1])));
                assert_ne!(crate::lighting_2d_gizmos::pick_marker(&state, &app, edge, viewport), Some(lamp));
            }
            for (lamp, point) in hidden {
                assert!(find_named_rect(&tree, &marker(lamp)).is_none(), "overlay at {point:?}");
                assert_ne!(pick(&app, &state, point, viewport), Some(lamp));
            }
            assert!(find_named_rect(&tree, &marker(free)).unwrap().contains(gap[0], gap[1]));
            click(&tree, gap, &mut state, &mut app);
            assert_eq!(state.selected, Some(free));
            let grid = state.show_grid;
            click(&tree, button, &mut state, &mut app);
            assert_ne!(state.show_grid, grid);

            state.select_entity(None, &app);
            let narrow = 280.0;
            let tree = pane(&state, &mut app, narrow, false);
            let viewport = find_named_rect(&tree, "scene_view").unwrap();
            let rail = find_named_rect(&tree, "SceneToolRail").unwrap();
            assert!(rail.y + rail.height <= viewport.y);
            let point = [viewport.x + 48.0, viewport.y + 25.0];
            let lamp = light_at(&mut app, &state, viewport, point);
            let point_2d = [point[0] + 40.0, point[1]];
            if let Some(entity) = light_2d {
                let at = crate::rect_tool::world_at(&state, point_2d, viewport);
                *app.world.get_mut::<LocalTransform>(entity).unwrap() = LocalTransform::from_translation(at);
            }
            app.tick_edit_only();
            let tree = pane(&state, &mut app, narrow, false);
            assert!(find_named_rect(&tree, &marker(lamp)).unwrap().contains(point[0], point[1]));
            if let Some(entity) = light_2d {
                assert!(tree.iter().any(|(_, node)| node.name == "scene_view::light2d_icon"
                    && node.computed_rect.contains(point_2d[0], point_2d[1])));
                assert_eq!(crate::lighting_2d_gizmos::pick_marker(&state, &app, point_2d, viewport), Some(entity));
            }
            click(&tree, point, &mut state, &mut app);
            assert_eq!(state.selected, Some(lamp));
        }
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
