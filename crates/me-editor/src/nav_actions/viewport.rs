use crate::{gizmo_drag::scene_ray, nav_panel::Tab, state::EditorState};
use me_app::App;
use me_ecs::WorldTransform;
use me_render::{NavAgentBodyGizmo, NavAgentGizmo, NavMeshGizmo, NavPathGizmo, SceneRenderer};
use me_scene::{NavAgent3D, NavAgentRuntime3D, NavMeshRegistry3D, NavMeshSurface3D, NavPathResult3D, NavPathStatus3D};

pub(crate) fn visible(app: &App, state: &EditorState) -> bool {
    !state.scene_is_2d && state.show_gizmos && (state.dock.is_tab_active("ai_navigation") || state.selected.is_some_and(|e| {
        app.world.get::<NavMeshSurface3D>(e).is_some() || app.world.get::<NavAgent3D>(e).is_some()
    }))
}

pub(crate) fn overlays(app: &App, state: &EditorState) -> (Option<NavMeshGizmo>, Option<NavAgentGizmo>) {
    if !visible(app, state) { return (None, None); }
    let registry = app.world.get_resource::<NavMeshRegistry3D>();
    let mesh = registry.filter(|_| state.nav.mesh).and_then(|r| Some(NavMeshGizmo {
        guid: r.active_guid, revision: r.revision, mesh: r.loaded_mesh.clone()?, islands: state.nav.islands,
    }));
    if !state.nav.path { return (mesh, None); }
    let selected_agent = state.selected.and_then(|e| Some((app.world.get::<NavAgent3D>(e)?, app.world.get::<WorldTransform>(e)?, app.world.get::<NavAgentRuntime3D>(e))));
    let settings = registry.and_then(|r| app.world.get::<NavMeshSurface3D>(r.active_surface?)).map(|surface| surface.settings).unwrap_or_default();
    let body = selected_agent.filter(|(agent, _, _)| agent.enabled).map(|(_, transform, runtime)| NavAgentBodyGizmo {
        origin: transform.translation(), radius: settings.agent_radius, height: settings.agent_height,
        velocity: runtime.map(|runtime| runtime.velocity).unwrap_or_default(),
    });
    let path = if state.is_playing {
        selected_agent.and_then(|(agent, transform, runtime)| {
            let runtime = runtime.filter(|_| agent.enabled)?;
            let goal = runtime.destination?;
            let start = transform.translation() - me_base::Vec3::Y * agent.base_offset;
            let mut waypoints = runtime.waypoints.get(runtime.current_segment.saturating_add(1)..).unwrap_or_default().to_vec();
            if !waypoints.is_empty() { waypoints.insert(0, start); }
            let status = runtime.last_path_status?;
            Some(NavPathGizmo { start, goal, extents: runtime.last_query_options.query_extents.into(),
                result: NavPathResult3D { status, waypoints, start_poly: runtime.current_poly, end_poly: None, link_spans: Vec::new() } })
        })
    } else { preview_path(app, state) };
    (mesh, (body.is_some() || path.is_some()).then_some(NavAgentGizmo { body, path }))
}

pub(super) fn preview_path(app: &App, state: &EditorState) -> Option<NavPathGizmo> {
    if state.is_playing || !super::link::scene3d(state) || !visible(app, state) || !state.nav.path
        || state.nav.tab != Tab::PathPreview || !state.nav.enabled { return None; }
    let (start, goal, options) = (state.nav.start, state.nav.goal, state.nav.options);
    let result = app.world.get_resource::<NavMeshRegistry3D>().map_or_else(me_scene::unavailable_path, |registry| registry.find_path(start, goal, options));
    (result.status != NavPathStatus3D::NavMeshUnavailable).then(|| NavPathGizmo { start, goal, extents: options.query_extents.into(), result })
}

pub(crate) fn pick(state: &mut EditorState, app: &mut App, cursor: [f32; 2], rect: me_ui::UiRect, shift: bool, ctrl: bool, renderer: Option<&SceneRenderer>) -> bool {
    if shift == ctrl || state.is_playing || !super::link::scene3d(state) || !visible(app, state) || !state.dock.is_tab_active("ai_navigation") || state.nav.tab != Tab::PathPreview || !state.nav.enabled { return false; }
    let settings = super::surface(app, state).and_then(|e| app.world.get::<NavMeshSurface3D>(e)).map(|surface| surface.settings).unwrap_or_default();
    let source = me_scene::collect_visible_nav_geometry_3d(&mut app.world, settings, |id| renderer.and_then(|r| r.cpu_mesh(id)),
        |entity| !state.hidden_entities.contains(&entity.to_bits()));
    let ray = scene_ray(state, cursor, rect);
    let distance = source.triangles.into_iter().fold(f32::INFINITY, |nearest, triangle| {
        let [a, b, c] = triangle.map(me_base::Vec3::from_array);
        me_render::gizmo::ray_triangle_t(ray.origin, ray.direction, a, b, c, nearest).unwrap_or(nearest)
    });
    if distance.is_finite() {
        let point = ray.origin + ray.direction * distance;
        if shift { state.nav.start = point; } else { state.nav.goal = point; }
    }
    true
}
