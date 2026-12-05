use super::*;

/// Observable reset and suppression state for a view-local Tooltip resolver.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TooltipInputBoundary {
    pub epoch: u64,
    pub suppressed_by_capture: bool,
    pub requires_external_move: bool,
    pub position: Option<[f32; 2]>,
}

#[derive(Default)]
pub(in crate::canvas_input) struct TooltipInput {
    pub boundary: TooltipInputBoundary,
    pub held: HashSet<(u64, MouseButton)>,
    scrolls: HashMap<Entity, [f32; 2]>,
}

impl TooltipInput {
    pub fn reset(&mut self) {
        self.held.clear();
        self.scrolls.clear();
        self.boundary.position = None;
        self.require_move();
    }

    pub fn track_scrolls(&mut self, frame: &CanvasFrame, world: &World) {
        let current: HashMap<_, _> = frame.nodes.iter().filter_map(|node| {
            let scroll = world.get::<me_scene::ScrollRect>(node.entity).filter(|scroll| scroll.enabled)?;
            Some((node.entity, scroll.normalized_position))
        }).collect();
        let changed = current.iter().any(|(entity, value)| self.scrolls.get(entity).is_some_and(|old| old != value));
        self.scrolls = current;
        if changed { self.require_move(); }
    }

    pub fn require_move(&mut self) {
        self.boundary.epoch = self.boundary.epoch.wrapping_add(1);
        self.boundary.requires_external_move = true;
    }
}
