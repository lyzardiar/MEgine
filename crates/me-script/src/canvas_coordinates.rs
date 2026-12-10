use me_ecs::{Entity, Resource, World};
use std::{any::Any, sync::{Arc, atomic::{AtomicBool, Ordering}}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLayoutRects {
    pub local: [f32; 4],
    pub parent: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasRaycastHit {
    pub entity: Entity,
    pub canvas: Entity,
    pub interactable: bool,
}

type RaycastQuery = dyn Fn([f32; 2]) -> Vec<CanvasRaycastHit> + Send + Sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptScrollRectBinding {
    pub owner: Entity,
    pub canvas: Entity,
    pub viewport: Entity,
    pub content: Entity,
}

type PointQuery = dyn Fn(Entity, [f32; 2]) -> Option<([f32; 2], bool)> + Send + Sync;
type RectQuery = dyn Fn(Entity) -> Option<CanvasLayoutRects> + Send + Sync;

struct CanvasGeometry {
    point: Box<PointQuery>,
    rect: Box<RectQuery>,
}

/// Immutable geometry from a completed layout of the main Game view.
#[derive(Clone, Resource)]
pub struct ScriptCanvasCoordinates {
    geometry: Arc<CanvasGeometry>,
    raycast: Option<Arc<RaycastQuery>>,
    layout_key: Option<Arc<dyn Any + Send + Sync>>,
    scrolls: Arc<std::collections::HashMap<Entity, (ScriptScrollRectBinding, [f64; 2])>>,
}

impl ScriptCanvasCoordinates {
    pub fn new(query: impl Fn(Entity, [f32; 2]) -> Option<([f32; 2], bool)> + Send + Sync + 'static) -> Self {
        Self::with_layout(query, |_| None)
    }

    pub fn with_layout(
        point: impl Fn(Entity, [f32; 2]) -> Option<([f32; 2], bool)> + Send + Sync + 'static,
        rect: impl Fn(Entity) -> Option<CanvasLayoutRects> + Send + Sync + 'static,
    ) -> Self {
        Self { geometry: Arc::new(CanvasGeometry { point: Box::new(point), rect: Box::new(rect) }), raycast: None, layout_key: None, scrolls: Default::default() }
    }

    pub fn with_raycast(mut self, query: impl Fn([f32; 2]) -> Vec<CanvasRaycastHit> + Send + Sync + 'static) -> Self {
        self.raycast = Some(Arc::new(query));
        self
    }

    pub fn raycast_all(&self, point: [f32; 2]) -> Vec<CanvasRaycastHit> {
        self.raycast.as_ref().map_or_else(Vec::new, |query| query(point))
    }

    pub fn with_scrolls(mut self, scrolls: impl IntoIterator<Item = (ScriptScrollRectBinding, [f64; 2])>) -> Self {
        self.scrolls = Arc::new(scrolls.into_iter().map(|(binding, value)| (binding.owner, (binding, value))).collect());
        self
    }

    pub(crate) fn scroll(&self, entity: Entity) -> Option<(ScriptScrollRectBinding, [f64; 2])> { self.scrolls.get(&entity).copied() }

    pub fn with_layout_key(mut self, key: impl Any + Send + Sync) -> Self {
        self.layout_key = Some(Arc::new(key));
        self
    }

    pub fn layout_key<T: Any>(&self) -> Option<&T> { self.layout_key.as_ref()?.downcast_ref() }
    pub fn invalidate(world: &mut World) { world.remove_resource::<Self>(); }
    pub(crate) fn query(&self, entity: Entity, point: [f32; 2]) -> Option<([f32; 2], bool)> { (self.geometry.point)(entity, point) }
    pub fn rect(&self, entity: Entity) -> Option<CanvasLayoutRects> { (self.geometry.rect)(entity) }
}

impl PartialEq for ScriptCanvasCoordinates {
    fn eq(&self, other: &Self) -> bool {
        let same_raycast = match (&self.raycast, &other.raycast) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_raycast && Arc::ptr_eq(&self.geometry, &other.geometry) && match (&self.layout_key, &other.layout_key) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

type SolveLayout = dyn Fn(&World, &[(Entity, String)], Option<&ScriptCanvasCoordinates>) -> Result<Option<ScriptCanvasCoordinates>, ()> + Send + Sync;
type ValidateScroll = dyn Fn(&World, ScriptScrollRectBinding) -> bool + Send + Sync;
type CommitScroll = dyn Fn(&mut World, ScriptScrollRectBinding, [f64; 2]) -> bool + Send + Sync;

/// The host publishes one source for each world's main Game view.
#[derive(Clone, Resource)]
pub struct ScriptCanvasLayoutSource {
    solve: Arc<SolveLayout>,
    solving: Arc<AtomicBool>,
    scroll: Option<(Arc<ValidateScroll>, Arc<CommitScroll>)>,
}

impl ScriptCanvasLayoutSource {
    pub fn new(solve: impl Fn(&World, &[(Entity, String)], Option<&ScriptCanvasCoordinates>) -> Result<Option<ScriptCanvasCoordinates>, ()> + Send + Sync + 'static) -> Self {
        Self { solve: Arc::new(solve), solving: Arc::new(AtomicBool::new(false)), scroll: None }
    }

    pub fn with_scroll(
        mut self,
        validate: impl Fn(&World, ScriptScrollRectBinding) -> bool + Send + Sync + 'static,
        commit: impl Fn(&mut World, ScriptScrollRectBinding, [f64; 2]) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.scroll = Some((Arc::new(validate), Arc::new(commit)));
        self
    }

    pub(crate) fn validate_scroll(&self, world: &World, binding: ScriptScrollRectBinding) -> bool {
        !world.get_resource::<crate::SceneSwitchQueue>().is_some_and(|queue| queue.is_tearing_down())
            && self.scroll.as_ref().is_some_and(|(validate, _)| validate(world, binding))
    }

    pub(crate) fn commit_scroll(&self, world: &mut World, binding: ScriptScrollRectBinding, value: [f64; 2]) -> bool {
        self.validate_scroll(world, binding) && self.scroll.as_ref().is_some_and(|(_, commit)| commit(world, binding, value))
    }

    pub fn invalidate(world: &mut World) {
        world.remove_resource::<Self>();
        ScriptCanvasCoordinates::invalidate(world);
    }

    /// Keep the guard alive through candidate publication.
    pub fn try_enter(&self) -> Option<impl Drop + '_> {
        struct Guard<'a>(&'a AtomicBool);
        impl Drop for Guard<'_> { fn drop(&mut self) { self.0.store(false, Ordering::Release); } }
        self.solving.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok()?;
        Some(Guard(&self.solving))
    }

    /// Return a complete candidate, an unchanged baseline, or a failed candidate.
    pub fn solve(&self, world: &World, text: &[(Entity, String)], previous: Option<&ScriptCanvasCoordinates>) -> Result<Option<ScriptCanvasCoordinates>, ()> {
        (self.solve)(world, text, previous)
    }
}

pub(crate) const RAYCAST_ALL: &str = "raycastCanvasAll";
pub(crate) const LOCAL_POINT: &str = "screenPointToLocalPointInRectangle";
pub(crate) const CONTAINS_POINT: &str = "rectangleContainsScreenPoint";
pub(crate) const LAYOUT_RECT: &str = "getCanvasLayoutRect";
pub(crate) const FLUSH_LAYOUT: &str = "forceUpdateCanvases";
pub(crate) const GET_SCROLL: &str = "getScrollRectNormalizedPosition";
pub(crate) const SET_SCROLL: &str = "setScrollRectNormalizedPosition";
