use me_ecs::{Entity, Resource, World};
use std::sync::Arc;

/// Immutable geometry from a completed layout of the main Game view.
#[derive(Clone, Resource)]
pub struct ScriptCanvasCoordinates(Arc<dyn Fn(Entity, [f32; 2]) -> Option<([f32; 2], bool)> + Send + Sync>);

impl ScriptCanvasCoordinates {
    pub fn new(query: impl Fn(Entity, [f32; 2]) -> Option<([f32; 2], bool)> + Send + Sync + 'static) -> Self { Self(Arc::new(query)) }

    pub fn invalidate(world: &mut World) { world.remove_resource::<Self>(); }

    pub(crate) fn query(&self, entity: Entity, point: [f32; 2]) -> Option<([f32; 2], bool)> { (self.0)(entity, point) }
}

impl PartialEq for ScriptCanvasCoordinates {
    fn eq(&self, other: &Self) -> bool { Arc::ptr_eq(&self.0, &other.0) }
}

pub(crate) const LOCAL_POINT: &str = "screenPointToLocalPointInRectangle";
pub(crate) const CONTAINS_POINT: &str = "rectangleContainsScreenPoint";
