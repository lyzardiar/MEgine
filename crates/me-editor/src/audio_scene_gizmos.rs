//! Scene-only spatial audio drawing and radius pointer capture.

use super::super::{Source, actions};
use crate::{kit, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_audio::{AudioSource, ListenerTelemetry};
use me_base::{Mat4, Vec2, Vec3, Vec4};
use me_ecs::{Entity, WorldTransform};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::f32::consts::TAU;

const MIN_COLOR: [f32; 4] = [0.96, 0.65, 0.14, 0.90];
const MAX_COLOR: [f32; 4] = [0.96, 0.65, 0.14, 0.42];
const SOURCE_ICON: &str = "scene_view::audio_source::";
const HANDLE_HIT_RADIUS: f32 = 10.0;
const PLANES: [(Vec3, Vec3); 3] = [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)];

#[derive(Default)]
pub(crate) struct Interaction {
    cursor: Option<Vec2>,
    drag: Option<AudioRadiusDragSession>,
}

struct AudioRadiusDragSession {
    entity: Entity,
    before: Source,
    center: Vec3,
    normal: Vec3,
    grab: Vec3,
    handle: (bool, usize),
}

struct View {
    matrix: Mat4,
    size: Vec2,
    axes: [Vec3; 2],
}

impl View {
    fn new(state: &EditorState, size: Vec2) -> Self {
        let camera = state.build_scene_camera(size.x / size.y.max(1.0));
        let (_, rotation) = state.scene_camera_pose();
        Self { matrix: camera.proj * camera.view, size, axes: [rotation * Vec3::X, rotation * Vec3::Y] }
    }

    fn screen(&self, clip: Vec4) -> Vec2 {
        let ndc = clip.truncate() / clip.w;
        (Vec2::new(ndc.x, -ndc.y) + Vec2::ONE) * self.size * 0.5
    }

    fn project(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.matrix * point.extend(1.0);
        (clip.is_finite() && clip.w > 0.0 && (0.0..=clip.w).contains(&clip.z)).then(|| self.screen(clip))
    }

    fn segment(&self, [a, b]: [Vec3; 2]) -> Option<[Vec2; 2]> {
        let mut ends = [a, b].map(|p| self.matrix * p.extend(1.0));
        for plane in [Vec4::Z, Vec4::W - Vec4::Z] {
            let [a, b] = ends.map(|p| plane.dot(p));
            if a < 0.0 && b < 0.0 { return None; }
            if a < 0.0 { ends[0] = ends[0].lerp(ends[1], a / (a - b)); }
            if b < 0.0 { ends[1] = ends[1].lerp(ends[0], b / (b - a)); }
        }
        ends.iter().all(|p| p.is_finite() && p.w > 0.0).then(|| ends.map(|p| self.screen(p)))
    }

    fn on_plane(&self, point: Vec2, center: Vec3, normal: Vec3) -> Option<Vec3> {
        let inv = self.matrix.inverse();
        let xy = (point / self.size * 2.0 - Vec2::ONE) * Vec2::new(1.0, -1.0);
        let [near, far] = [0.0, 1.0].map(|z| inv.project_point3(xy.extend(z)));
        let ray = far - near;
        let t = (center - near).dot(normal) / ray.dot(normal);
        (t.is_finite() && t >= 0.0).then(|| near + ray * t).filter(|p| p.is_finite())
    }
}

fn position(app: &App, state: &EditorState, entity: Entity) -> Option<Vec3> {
    if state.hidden_entities.contains(&entity.to_bits()) || !EditorState::is_entity_active(app, entity) { return None; }
    let position = app.world.get::<WorldTransform>(entity)?.translation();
    position.is_finite().then_some(position)
}

fn radii(source: &Source) -> [f32; 2] {
    let (min, max) = actions::effective_range(source);
    [min, max]
}

fn selected(app: &App, state: &EditorState) -> Option<(Entity, Vec3, Source)> {
    let entity = state.selected?;
    Some((entity, position(app, state, entity)?, actions::source(app, entity).filter(|source| source.spatial)?))
}

fn handles(view: &View, center: Vec3, source: &Source) -> impl Iterator<Item = (bool, usize, Vec2)> {
    let [x, y] = view.axes;
    radii(source).into_iter().enumerate().flat_map(move |(ring, radius)| {
        [x, y, -x, -y].into_iter().enumerate().filter_map(move |(index, direction)| {
            let point = view.project(center + direction * radius)?;
            (point.cmpge(Vec2::ZERO).all() && point.cmple(view.size).all()).then_some((ring == 0, index, point))
        })
    })
}

fn handle_at(view: &View, center: Vec3, source: &Source, cursor: Vec2) -> Option<(bool, usize)> {
    handles(view, center, source).filter_map(|(min, index, point)| {
        let distance = point.distance_squared(cursor);
        (distance <= HANDLE_HIT_RADIUS * HANDLE_HIT_RADIUS).then_some((min, index, distance))
    }).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(min, index, _)| (min, index))
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    if !crate::viewport_scene::gizmo_types::audio(state) || !matches!(tree.get(parent).map(|node| &node.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let view = View::new(state, Vec2::from_array(size));
    let viewport = UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] };
    let listener = me_scene::resolve_scene_audio_listener(&app.world);
    let active = state.audio.scene_gizmos.drag.as_ref();
    let selection = selected(app, state);
    if let Some((_, center, source)) = &selection {
        let shapes = layer(tree, parent, "scene_view::audio_ranges", Vec2::ZERO, view.size);
        let [min, max] = radii(source);
        for (radius, color, width) in [(min, MIN_COLOR, 1.5), (max, if active.is_some() { pk::PINK } else { MAX_COLOR }, 1.0)] {
            for &(u, v) in &PLANES[..if state.scene_is_2d { 1 } else { 3 }] {
                let sample = |i: usize| {
                    let (sin, cos) = ((i % 48) as f32 * TAU / 48.0).sin_cos();
                    *center + (u * cos + v * sin) * radius
                };
                for i in 0..48 {
                    if let Some(segment) = view.segment([sample(i), sample(i + 1)]) {
                        named_stroke_segment(tree, shapes, viewport, segment, color, width, false, "scene_view::audio_ranges::stroke");
                    }
                }
            }
        }
        let handles = (!state.is_playing).then(|| handles(&view, *center, source)).into_iter().flatten().map(|(_, _, point)| point);
        draw_link(tree, parent, &view, viewport, *center, [min, max], &listener, handles);
    }
    if let Some(point) = view.project(listener.position) {
        if let Some(entity) = listener.active {
            let axes = layer(tree, parent, "scene_view::audio_listener_axes", Vec2::ZERO, view.size);
            let forward = app.world.get::<WorldTransform>(entity).map_or(Vec3::NEG_Z, |transform| -transform.to_mat4().z_axis.truncate().normalize_or_zero());
            for (axis, color) in [(listener.right, pk::AXIS_X), (forward, pk::IC_CANVAS)] {
                if let Some([a, b]) = view.segment([listener.position, listener.position + axis]) {
                    let tip = a + (b - a).normalize_or_zero() * 36.0;
                    named_stroke_segment(tree, axes, viewport, [a, tip], color, 1.0, false, "scene_view::audio_listener_axes::stroke");
                }
            }
            if viewport.contains(point.x, point.y) { icon(tree, parent, "scene_view::audio_listener", ic::BELL, point, pk::IC_AUDIO, true); }
        } else if selection.is_some() && viewport.contains(point.x, point.y) {
            let badge = layer(tree, parent, "scene_view::audio_fallback", Vec2::ZERO, view.size);
            icon(tree, badge, "scene_view::audio_fallback::bell", ic::BELL, point, pk::WARN, true);
            let corners = [Vec2::new(-9.0, -9.0), Vec2::new(9.0, -9.0), Vec2::new(9.0, 9.0), Vec2::new(-9.0, 9.0)];
            for i in 0..4 {
                named_stroke_segment(tree, badge, viewport, [point + corners[i], point + corners[(i + 1) % 4]], pk::WARN, 1.0, true, "scene_view::audio_fallback::dash");
            }
        }
    }
    if let Some(component) = app.world.component_id::<AudioSource>() {
        for row in app.world.archetypes().iter().filter(|a| a.contains(component)).flat_map(|a| a.entities()) {
            let entity = row.id();
            if let Some(point) = position(app, state, entity).and_then(|p| view.project(p)).filter(|p| viewport.contains(p.x, p.y)) {
                icon(tree, parent, &format!("{SOURCE_ICON}{}", entity.to_bits()), ic::MUSIC, point, pk::IC_AUDIO, false);
            }
        }
    }
    if !state.is_playing && let Some((_, center, source)) = &selection {
        let hovered = state.audio.scene_gizmos.cursor.and_then(|p| handle_at(&view, *center, source, p));
        for (min, index, point) in handles(&view, *center, source) {
            let ring = if min { "Min" } else { "Max" };
            let hot = active.map_or(hovered, |drag| Some(drag.handle)) == Some((min, index));
            let node = tree.spawn(format!("SceneAudio{ring}Handle_{index}"), WidgetKind::Panel, UiStyle {
                width: Some(8.0), height: Some(8.0), absolute_pos: Some((point - Vec2::splat(4.0)).to_array()), overlay: true, hit_test_transparent: true,
                fill_color: if hot { pk::PINK } else { pk::IC_AUDIO }, border_width: 1.0, border_color: pk::HI, corner_radius: 0.0, ..Default::default()
            });
            tree.add_child(parent, node);
        }
    }
}

fn layer(tree: &mut UiTree, parent: UiNodeId, name: &str, point: Vec2, size: Vec2) -> UiNodeId {
    let id = tree.spawn(name, WidgetKind::Panel, UiStyle { width: Some(size.x), height: Some(size.y), absolute_pos: Some(point.to_array()), overlay: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, id);
    id
}

fn icon(tree: &mut UiTree, parent: UiNodeId, name: &str, glyph: char, point: Vec2, color: [f32; 4], transparent: bool) {
    let id = kit::icon(tree, name, glyph, 14.0, color);
    tree.set_style(id, UiStyle { absolute_pos: Some((point - Vec2::splat(9.0)).to_array()), overlay: true, hit_test_transparent: transparent, ..tree.get(id).unwrap().style });
    tree.add_child(parent, id);
}

fn draw_link(tree: &mut UiTree, parent: UiNodeId, view: &View, viewport: UiRect, center: Vec3, [min, max]: [f32; 2], listener: &ListenerTelemetry, handles: impl Iterator<Item = Vec2>) {
    let distance = center.distance(listener.position);
    let muted = distance >= max;
    let color = if listener.active.is_none() { pk::WARN } else if muted { pk::MUTED } else { [pk::OK[0], pk::OK[1], pk::OK[2], 0.75] };
    let line = layer(tree, parent, "SceneAudioLinkLine", Vec2::ZERO, view.size);
    if let Some(segment) = view.segment([center, listener.position]) {
        named_stroke_segment(tree, line, viewport, segment, color, 1.0, false, "SceneAudioLinkLine::stroke");
    }
    let Some(midpoint) = view.project(center.lerp(listener.position, 0.5)).filter(|p| viewport.contains(p.x, p.y)) else { return };
    let (gain, pan) = me_audio::evaluate_source_spatial(listener.position, listener.right, center, min, max);
    let readout = if muted { format!("d = {distance:.1}u · Muted (Playing)") } else { format!("d = {distance:.2}u · G = {gain:.2} · Pan = {pan:+.2}") };
    let size = Vec2::new(kit::measure(&readout, 11.0, FontKind::Mono) + 14.0, 21.0);
    let occupied: Vec<_> = handles.chain([center, listener.position].into_iter().filter_map(|point| view.project(point))).collect();
    let Some(point) = capsule_position(view.size, size, midpoint, &occupied) else { return };
    let capsule = layer(tree, line, "SceneAudioLinkLine::capsule", point, size);
    let text = kit::text(tree, "SceneAudioLinkLine::readout", &readout, 11.0, if muted { pk::MUTED } else { color }, FontKind::Mono, None);
    let style = &mut tree.get_mut(capsule).unwrap().style;
    style.fill_color = pk::EDITOR;
    style.corner_radius = 8.0;
    tree.set_style(text, UiStyle { absolute_pos: Some([6.0, 2.0]), ellipsis: false, hit_test_transparent: true, ..tree.get(text).unwrap().style });
    tree.add_child(capsule, text);
}

fn capsule_position(viewport: Vec2, size: Vec2, midpoint: Vec2, occupied: &[Vec2]) -> Option<Vec2> {
    let limit = viewport - size;
    if limit.cmplt(Vec2::ZERO).any() { return None; }
    let preferred = (midpoint + Vec2::new(-size.x * 0.5, 4.0)).clamp(Vec2::ZERO, limit);
    let gap = HANDLE_HIT_RADIUS + 3.0;
    // The nearest free position lies at the preferred coordinate or along a protected edge.
    let candidates = |axis: usize| std::iter::once(preferred[axis]).chain(occupied.iter().flat_map(move |point| {
        [point[axis] - gap - size[axis], point[axis] + gap].map(|value| value.clamp(0.0, limit[axis]))
    }));
    candidates(0).flat_map(|x| candidates(1).map(move |y| Vec2::new(x, y)))
        .filter(|point| occupied.iter().all(|&center| point.cmpge(center + Vec2::splat(gap)).any() || (*point + size).cmple(center - Vec2::splat(gap)).any()))
        .min_by(|a, b| a.distance_squared(preferred).total_cmp(&b.distance_squared(preferred)))
}

#[path = "audio_scene_gizmo_input.rs"]
mod input;
pub(crate) use input::{captured, finish, motion, pointer, pointer_left};

#[cfg(test)]
#[path = "audio_scene_gizmo_tests.rs"]
mod tests;
