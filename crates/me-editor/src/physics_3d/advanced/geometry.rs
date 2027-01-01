use super::{apply, collect, common, numbers, writable};
use crate::{menu_engine::{MenuEntry, item_ex}, state::{CompKind, EditorState, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_physics::{BodyKind, CharacterController3D, Collider3D, ColliderGeometry3D as Geometry, ColliderShape3D, CompoundColliderPart3D, RigidBody3D};
use me_scene::{SceneOp, physics_3d_inspector::{CHARACTER_CONTROLLER_3D, COLLIDER_GEOMETRY_3D, FieldValue}};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

use super::super::{actions, inspector::Form};

const NUM: &str = "Input_P3Geometry_";
const CMD: &str = "Btn_P3Geometry_";
pub(crate) const SHAPES: [(&str, &str, char); 6] = [
    ("ColShape_Box", "Box", ic::BOX), ("ColShape_Sphere", "Sphere", ic::CIRCLE), ("ColShape_Capsule", "Capsule", ic::SHAPES),
    ("ColShape_Compound", "Compound", ic::LAYERS), ("ColShape_ConvexHull", "Convex Hull", ic::HEXAGON), ("ColShape_TriMesh", "Triangle Mesh", ic::SHAPES),
];
const PAGE_SIZE: usize = 4;

fn geometry(app: &App, entity: Entity) -> Option<&Geometry> { app.world.get(entity) }
fn complex_kind(geometry: &Geometry) -> usize {
    match geometry {
        Geometry::Compound { .. } => 3,
        Geometry::ConvexHull { .. } => 4,
        Geometry::TriMesh { .. } => 5,
        Geometry::HeightField { .. } => 6,
    }
}

pub(crate) fn shape(app: &App, entity: Entity) -> Option<usize> {
    let col = app.world.get::<Collider3D>(entity)?;
    Some(geometry(app, entity).map_or_else(|| actions::shape_kind(col.shape), complex_kind))
}

pub(crate) fn shape_label(app: &App, targets: &[Entity]) -> Option<&'static str> {
    common(targets, |e| shape(app, e)).map(|kind| SHAPES.get(kind).map_or("Height Field", |s| s.1))
}

pub(crate) fn has_any(app: &App, targets: &[Entity]) -> bool { targets.iter().any(|&e| geometry(app, e).is_some()) }

pub(super) fn editable(state: &EditorState, app: &App) -> bool {
    let targets = state.inspected_entities();
    writable(state, targets, CompKind::Collider) && targets.iter().all(|&e| app.world.get::<Collider3D>(e).is_some_and(|col| col.enabled))
}

fn compatible(a: &Geometry, b: &Geometry) -> bool {
    match (a, b) {
        (Geometry::Compound { parts: a }, Geometry::Compound { parts: b }) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| std::mem::discriminant(&a.shape) == std::mem::discriminant(&b.shape)),
        (Geometry::ConvexHull { points: a }, Geometry::ConvexHull { points: b }) => a.len() == b.len(),
        (Geometry::TriMesh { vertices: v_a, indices: i_a }, Geometry::TriMesh { vertices: v_b, indices: i_b }) => v_a.len() == v_b.len() && i_a == i_b,
        (Geometry::HeightField { nrows: r_a, ncols: c_a, .. }, Geometry::HeightField { nrows: r_b, ncols: c_b, .. }) => r_a == r_b && c_a == c_b,
        _ => false,
    }
}

pub(super) fn same_structure(app: &App, targets: &[Entity]) -> bool {
    let Some((&first, rest)) = targets.split_first() else { return false; };
    let Some(initial) = geometry(app, first) else { return false; };
    rest.iter().all(|&e| geometry(app, e).is_some_and(|next| compatible(initial, next)))
}

fn default_part(kind: usize) -> CompoundColliderPart3D {
    CompoundColliderPart3D { shape: actions::default_shape(kind), translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0] }
}

fn default_geometry(kind: usize) -> Geometry {
    match kind {
        3 => Geometry::Compound { parts: vec![default_part(0)] },
        4 => {
            let FieldValue::Geometry(default) = COLLIDER_GEOMETRY_3D.fields[0].default_value() else { unreachable!("geometry descriptor default") };
            *default
        }
        _ => Geometry::TriMesh { vertices: vec![[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.0, 0.5, 0.0]], indices: vec![[0, 1, 2]] },
    }
}

fn validate_kind(app: &App, entity: Entity, kind: usize) -> Result<(), &'static str> {
    if kind == 5 && app.world.get::<RigidBody3D>(entity).is_some_and(|rb| rb.kind == BodyKind::Dynamic) { return Err("Triangle Mesh requires a standalone, fixed, or kinematic collider"); }
    if matches!(kind, 3 | 5) && app.world.get::<CharacterController3D>(entity).is_some_and(|controller| controller.enabled)
        && CHARACTER_CONTROLLER_3D.available(&app.world, entity).is_ok() {
        return Err("An enabled Character Controller requires a primitive or Convex Hull");
    }
    Ok(())
}

fn geometry_op(app: &App, e: Entity, next: Geometry) -> Result<Option<SceneOp>, &'static str> {
    if geometry(app, e) == Some(&next) { return Ok(None); }
    validate_kind(app, e, complex_kind(&next))?;
    if !next.is_valid_authoring() { return Err("Geometry is invalid. Check dimensions, vertices or triangle indices."); }
    COLLIDER_GEOMETRY_3D.fields[0].edit(&app.world, e, FieldValue::Geometry(Box::new(next))).map(Some).ok_or("Geometry is read-only")
}

pub(crate) fn shape_entries(state: &EditorState, app: &App, owner_editable: bool) -> Vec<MenuEntry> {
    let targets = state.inspected_entities();
    let current = common(targets, |e| shape(app, e));
    SHAPES.into_iter().enumerate().map(|(kind, (id, label, icon))| {
        let reason = targets.iter().find_map(|&e| validate_kind(app, e, kind).err()).unwrap_or("");
        item_ex(id, Some(icon), label, reason, owner_editable && reason.is_empty(), current == Some(kind))
    }).collect()
}

pub(crate) fn is_shape_action(name: &str) -> bool { SHAPES.iter().any(|&(id, ..)| id == name) }

pub(super) fn focusable(name: &str) -> bool { name.starts_with(CMD) || Cell::parse(name).is_some() }

pub(crate) fn pick_shape(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(kind) = SHAPES.iter().position(|&(id, ..)| id == name) else { return false; };
    if state.open_menu != OpenMenu::ColliderShapePick { return true; }
    state.close_menus();
    if !editable(state, app) { return true; }
    let unify_structure = kind >= 3 && !same_structure(app, state.inspected_entities());
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        if !unify_structure && shape(app, e) == Some(kind) { continue; }
        if kind < 3 {
            ops.extend(COLLIDER_GEOMETRY_3D.remove(&app.world, e));
            ops.extend(actions::collider_edit(name, e, app.world.get::<Collider3D>(e).copied()));
        } else {
            match geometry_op(app, e, default_geometry(kind)) {
                Ok(op) => ops.extend(op),
                Err(reason) => { state.status_message = reason.into(); return true; }
            }
        }
    }
    apply(state, app, "Change Collider 3D Shape", ops);
    true
}

#[derive(Clone, Copy)]
enum List { Parts, Points, Vertices, Triangles }

impl List {
    fn parse(key: &str) -> Option<Self> {
        Some(match key { "Parts" => Self::Parts, "Points" => Self::Points, "Vertices" => Self::Vertices, "Triangles" => Self::Triangles, _ => return None })
    }
    fn key(self) -> &'static str { match self { Self::Parts => "Parts", Self::Points => "Points", Self::Vertices => "Vertices", Self::Triangles => "Triangles" } }
    fn length(self, value: &Geometry) -> Option<usize> {
        match (self, value) {
            (Self::Parts, Geometry::Compound { parts }) => Some(parts.len()),
            (Self::Points, Geometry::ConvexHull { points }) => Some(points.len()),
            (Self::Vertices, Geometry::TriMesh { vertices, .. }) => Some(vertices.len()),
            (Self::Triangles, Geometry::TriMesh { indices, .. }) => Some(indices.len()),
            _ => None,
        }
    }
    fn add(self, value: &mut Geometry) -> Option<()> {
        match (self, value) {
            (Self::Parts, Geometry::Compound { parts }) => parts.push(CompoundColliderPart3D { translation: [parts.len() as f32, 0.0, 0.0], ..default_part(0) }),
            (Self::Points, Geometry::ConvexHull { points }) => points.push([0.0, 1.0 + points.len() as f32 * 0.1, 0.0]),
            (Self::Vertices, Geometry::TriMesh { vertices, .. }) => vertices.push([0.0, 1.0 + vertices.len() as f32 * 0.1, 0.0]),
            (Self::Triangles, Geometry::TriMesh { vertices, indices }) => {
                let start = u32::try_from(vertices.len()).ok()?.checked_add(2)? - 2;
                let x = indices.len() as f32;
                vertices.extend([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]]);
                indices.push([start, start + 1, start + 2]);
            }
            _ => return None,
        }
        Some(())
    }
    fn removal_allowed(self, value: &Geometry, index: usize) -> bool {
        if self.length(value).is_none_or(|len| index >= len) { return false; }
        match (self, value) {
            (Self::Parts, Geometry::Compound { parts }) => parts.len() > 1,
            (Self::Points, Geometry::ConvexHull { points }) => points.len() > 4,
            (Self::Vertices, Geometry::TriMesh { indices, .. }) => indices.iter().flatten().all(|&i| i as usize != index),
            (Self::Triangles, Geometry::TriMesh { indices, .. }) => indices.len() > 1,
            _ => false,
        }
    }
    fn remove(self, value: &mut Geometry, index: usize) -> Result<(), &'static str> {
        if !self.removal_allowed(value, index) { return Err("Keep the minimum geometry and remove triangle references first"); }
        match (self, value) {
            (Self::Parts, Geometry::Compound { parts }) => { parts.remove(index); }
            (Self::Points, Geometry::ConvexHull { points }) => { points.remove(index); }
            (Self::Vertices, Geometry::TriMesh { vertices, indices }) => {
                vertices.remove(index);
                for i in indices.iter_mut().flatten() { if *i as usize > index { *i -= 1; } }
            }
            (Self::Triangles, Geometry::TriMesh { indices, .. }) => { indices.remove(index); }
            _ => return Err("List has changed"),
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Property { Point, Vertex, Triangle, Translation, Rotation, Extents, Radius, HalfHeight }

impl Property {
    fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "Point" => Self::Point, "Vertex" => Self::Vertex, "Triangle" => Self::Triangle,
            "Translation" => Self::Translation, "Rotation" => Self::Rotation,
            "Extents" => Self::Extents, "Radius" => Self::Radius, "HalfHeight" => Self::HalfHeight,
            _ => return None,
        })
    }
    fn key(self) -> &'static str {
        match self {
            Self::Point => "Point", Self::Vertex => "Vertex", Self::Triangle => "Triangle",
            Self::Translation => "Translation", Self::Rotation => "Rotation",
            Self::Extents => "Extents", Self::Radius => "Radius", Self::HalfHeight => "HalfHeight",
        }
    }
    fn axes(self) -> usize { match self { Self::Rotation => 4, Self::Radius | Self::HalfHeight => 1, _ => 3 } }
}

pub(super) struct Cell { property: Property, index: usize, axis: usize }

impl Cell {
    pub(super) fn parse(name: &str) -> Option<Self> {
        let (part, rest) = name.strip_prefix(NUM)?.split_once('_')?;
        let (index, axis) = rest.split_once('_')?;
        let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, "W" => 3, _ => return None };
        let property = Property::parse(part)?;
        (axis < property.axes()).then_some(Self { property, index: index.parse().ok()?, axis })
    }
    pub(super) fn read(&self, app: &App, entity: Entity) -> Option<f64> {
        let index = self.index;
        let axis = self.axis;
        let float = match (self.property, geometry(app, entity)?) {
            (Property::Point, Geometry::ConvexHull { points }) => points.get(index)?[axis],
            (Property::Vertex, Geometry::TriMesh { vertices, .. }) => vertices.get(index)?[axis],
            (Property::Triangle, Geometry::TriMesh { indices, .. }) => return Some(f64::from(indices.get(index)?[axis])),
            (property, Geometry::Compound { parts }) => {
                let part = parts.get(index)?;
                match (property, part.shape) {
                    (Property::Translation, _) => part.translation[axis],
                    (Property::Rotation, _) => part.rotation[axis],
                    (Property::Extents, ColliderShape3D::Cuboid { half_extents }) => half_extents[axis],
                    (Property::Radius, ColliderShape3D::Ball { radius }) => radius,
                    (Property::Radius | Property::HalfHeight, shape) => {
                        let (_, half, radius) = actions::capsule(shape)?;
                        if matches!(property, Property::Radius) { radius } else { half }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(f64::from(float))
    }
    pub(super) fn edit(&self, app: &App, entity: Entity, text: &str) -> Result<Option<SceneOp>, &'static str> {
        let mut value = geometry(app, entity).cloned().ok_or("Geometry no longer exists")?;
        let old = self.read(app, entity).ok_or("Geometry row no longer exists")?;
        let (index, axis) = (self.index, self.axis);
        if let (Property::Triangle, Geometry::TriMesh { indices, .. }) = (self.property, &mut value) {
            indices[index][axis] = text.trim().parse::<u32>().map_err(|_| "Enter a whole vertex index")?;
            return geometry_op(app, entity, value);
        }
        let number = crate::inspector_actions::resolve_number(text, old as f32).filter(|v| v.is_finite()).ok_or("Enter a finite number")?;
        match (self.property, &mut value) {
            (Property::Point, Geometry::ConvexHull { points }) => points[index][axis] = number,
            (Property::Vertex, Geometry::TriMesh { vertices, .. }) => vertices[index][axis] = number,
            (property, Geometry::Compound { parts }) => {
                let part = &mut parts[index];
                match (property, &mut part.shape) {
                    (Property::Translation, _) => part.translation[axis] = number,
                    (Property::Rotation, _) => part.rotation[axis] = number,
                    (Property::Extents, ColliderShape3D::Cuboid { half_extents }) => half_extents[axis] = number,
                    (Property::Radius, ColliderShape3D::Ball { radius }) => *radius = number,
                    (Property::Radius | Property::HalfHeight, shape) => {
                        let (dir, mut half, mut radius) = actions::capsule(*shape).ok_or("Part shape has changed")?;
                        if matches!(property, Property::Radius) { radius = number; } else { half = number; }
                        *shape = actions::capsule_shape(dir, half, radius);
                    }
                    _ => return Err("Part shape has changed"),
                }
            }
            _ => return Err("Geometry type has changed"),
        }
        geometry_op(app, entity, value)
    }
}

fn command_id(action: &str, list: List, index: usize) -> String { format!("{CMD}{action}_{}_{index}", list.key()) }

fn page(state: &EditorState, list: List, count: usize) -> usize {
    state.physics_3d_ui.geometry_pages.as_ref().filter(|(owner, _)| owner.as_slice() == state.inspected_entities()).map_or(0, |(_, pages)| pages[list as usize]).min(count.saturating_sub(1) / PAGE_SIZE)
}

fn row_fields(form: &Form<'_>, tree: &mut UiTree, parent: UiNodeId, property: Property, index: usize, label: &str, allowed: bool) {
    let prefix = format!("{NUM}{}_{index}", property.key());
    numbers(tree, form, parent, &prefix, label, property.axes(), allowed, |axis| {
        common(form.state.inspected_entities(), |e| Cell { property, index, axis }.read(form.app, e))
            .map(|value| if matches!(property, Property::Triangle) { (value as u32).to_string() } else { (value as f32).to_string() })
    });
}

fn compound_rows(form: &Form<'_>, tree: &mut UiTree, parent: UiNodeId, index: usize, part: &CompoundColliderPart3D, allowed: bool) {
    let (kind, capsule) = (actions::shape_kind(part.shape), actions::capsule(part.shape));
    let title = format!("Part {index} · {}", SHAPES[kind].1);
    form.message(tree, parent, &format!("P3GeometryPart_{index}"), &title, pk::TEXT);
    let row = crate::kit::row(tree, format!("P3GeometryPartKinds_{index}"), 24.0, 4.0, [0.0; 2]);
    tree.add_child(parent, row);
    for (new_kind, &(_, label, _)) in SHAPES[..3].iter().enumerate() {
        form.button(tree, row, &command_id(["Box", "Sphere", "Capsule"][new_kind], List::Parts, index), label, allowed && kind != new_kind);
    }
    row_fields(form, tree, parent, Property::Translation, index, "Position", allowed);
    row_fields(form, tree, parent, Property::Rotation, index, "Rotation (Quaternion)", allowed);
    if let Some((dir, _, _)) = capsule {
        let row = form.row(tree, parent, &format!("P3GeometryPartDirection_{index}"), "Direction", true);
        for (next, label) in ["X", "Y", "Z"].into_iter().enumerate() { form.button(tree, row, &command_id(["AxisX", "AxisY", "AxisZ"][next], List::Parts, index), label, allowed && next != dir); }
        row_fields(form, tree, parent, Property::HalfHeight, index, "Segment Half Length", allowed);
    }
    if kind == 0 { row_fields(form, tree, parent, Property::Extents, index, "Half Extents", allowed); }
    else { row_fields(form, tree, parent, Property::Radius, index, "Radius", allowed); }
}

fn list_rows(form: &Form<'_>, tree: &mut UiTree, parent: UiNodeId, value: &Geometry, list: List, allowed: bool) {
    let count = list.length(value).unwrap_or(0);
    let page = page(form.state, list, count);
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(count);
    let heading = format!("{} ({count})", list.key());
    form.message(tree, parent, &format!("P3GeometryList_{}", list.key()), &heading, pk::TEXT);
    for index in start..end {
        match (list, value) {
            (List::Parts, Geometry::Compound { parts }) => compound_rows(form, tree, parent, index, &parts[index], allowed),
            (List::Points, _) => row_fields(form, tree, parent, Property::Point, index, &format!("Point {index}"), allowed),
            (List::Vertices, _) => row_fields(form, tree, parent, Property::Vertex, index, &format!("Vertex {index}"), allowed),
            (List::Triangles, _) => row_fields(form, tree, parent, Property::Triangle, index, &format!("Triangle {index} Indices"), allowed),
            _ => {}
        }
        let remove = allowed && form.state.inspected_entities().iter().all(|&e| geometry(form.app, e).is_some_and(|value| list.removal_allowed(value, index)));
        form.button(tree, parent, &command_id("Remove", list, index), &format!("Remove {index}"), remove);
    }
    if count > PAGE_SIZE {
        let row = form.row(tree, parent, &format!("P3GeometryPage_{}", list.key()), &format!("{}–{} of {count}", start + 1, end), true);
        form.button(tree, row, &command_id("Page", list, page.saturating_sub(1)), "Previous", page > 0);
        form.button(tree, row, &command_id("Page", list, page + 1), "Next", end < count);
    }
    let label = match list { List::Parts => "Add Part", List::Points => "Add Point", List::Vertices => "Add Vertex", List::Triangles => "Add Triangle" };
    form.button(tree, parent, &command_id("Add", list, 0), label, allowed);
}

pub(in super::super) fn build(tree: &mut UiTree, form: &Form<'_>, panel: UiNodeId) {
    let targets = form.state.inspected_entities();
    let Some((&first, _)) = targets.split_first() else { return; };
    if !has_any(form.app, targets) { return; }
    let allowed = editable(form.state, form.app);
    if !same_structure(form.app, targets) {
        form.message(tree, panel, "P3GeometryMixed", "Geometry structure differs. Choose a shape to edit matching rows.", pk::MUTED);
        return;
    }
    let value = geometry(form.app, first).unwrap();
    if let Geometry::HeightField { nrows, ncols, scale, .. } = value {
        form.message(
            tree,
            panel,
            "P3GeometryHeightField",
            &format!("HeightField ({ncols}x{nrows}, {:.1}x{:.1}x{:.1}m) managed by Terrain 3D.", scale[0], scale[1], scale[2]),
            pk::MUTED,
        );
        return;
    }
    let lists: &[_] = match value {
        Geometry::Compound { .. } => &[List::Parts],
        Geometry::ConvexHull { .. } => &[List::Points],
        Geometry::TriMesh { .. } => &[List::Vertices, List::Triangles],
        Geometry::HeightField { .. } => &[],
    };
    let folded = form.state.canvas_fields_folded.contains("Fold_P3Geometry");
    crate::insp_widgets::section_fold(tree, form.state, panel, "Fold_P3Geometry", "Geometry Data", !folded);
    if !folded { for &list in lists { list_rows(form, tree, panel, value, list, allowed); } }
    form.button(tree, panel, "Btn_P3Geometry_Reset", "Reset Geometry", allowed);
    form.button(tree, panel, "Btn_P3Geometry_Primitive", "Use Base Shape", allowed);
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == "Fold_P3Geometry" {
        if !state.canvas_fields_folded.remove("Fold_P3Geometry") { state.canvas_fields_folded.insert("Fold_P3Geometry"); }
        return true;
    }
    let Some(command) = name.strip_prefix(CMD) else { return false; };
    let targets = state.inspected_entities();
    if !same_structure(app, targets) { return true; }
    if command == "Primitive" && editable(state, app) {
        let ops = targets.iter().filter_map(|&e| COLLIDER_GEOMETRY_3D.remove(&app.world, e)).collect();
        apply(state, app, "Remove Collider Geometry 3D", ops);
        return true;
    }
    if command == "Reset" && editable(state, app) {
        match collect(targets, |e| geometry_op(app, e, default_geometry(complex_kind(geometry(app, e).unwrap())))) {
            Ok(ops) => apply(state, app, "Reset Collider Geometry 3D", ops),
            Err(reason) => state.status_message = reason.into(),
        }
        return true;
    }
    let mut parts = command.split('_');
    let (Some(action), Some(list), Some(index)) = (parts.next(), parts.next().and_then(List::parse), parts.next().and_then(|value| value.parse::<usize>().ok())) else { return true; };
    if action == "Page" {
        if let Some(count) = targets.first().and_then(|&e| geometry(app, e)).and_then(|value| list.length(value)) {
            let targets = targets.to_vec();
            let pages = state.physics_3d_ui.geometry_pages.get_or_insert_with(|| (targets.clone(), [0; 4]));
            if pages.0 != targets { *pages = (targets, [0; 4]); }
            pages.1[list as usize] = index.min(count.saturating_sub(1) / PAGE_SIZE);
        }
        return true;
    }
    if !editable(state, app) { return true; }
    let result = collect(targets, |e| {
        let mut value = geometry(app, e).cloned().ok_or("Geometry no longer exists")?;
        match action {
            "Add" => { list.add(&mut value).ok_or("List has changed")?; }
            "Remove" => list.remove(&mut value, index)?,
            _ => {
                let Geometry::Compound { parts } = &mut value else { return Err("Part list has changed"); };
                let part = parts.get_mut(index).ok_or("Part no longer exists")?;
                part.shape = match action {
                    "Box" => actions::default_shape(0),
                    "Sphere" => actions::default_shape(1),
                    "Capsule" => actions::default_shape(2),
                    "AxisX" | "AxisY" | "AxisZ" => {
                        let (_, half, radius) = actions::capsule(part.shape).ok_or("Part is not a capsule")?;
                        let axis = match action { "AxisX" => 0, "AxisY" => 1, _ => 2 };
                        actions::capsule_shape(axis, half, radius)
                    }
                    _ => return Err("Unknown geometry command"),
                };
            }
        }
        geometry_op(app, e, value)
    });
    match result { Ok(ops) => apply(state, app, "Edit Collider Geometry 3D", ops), Err(reason) => state.status_message = reason.into() }
    true
}
