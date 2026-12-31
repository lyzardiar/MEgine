//! Transient world-space lines consumed by the editor Scene view.

use me_ecs::{Resource, World, bevy_ecs};

const MAX_LINES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptGizmoLine {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Default, Resource)]
pub struct ScriptSceneGizmos(Vec<ScriptGizmoLine>);

impl ScriptSceneGizmos {
    pub fn lines(&self) -> &[ScriptGizmoLine] { &self.0 }

    pub fn begin_frame(world: &mut World) {
        if let Some(mut gizmos) = world.get_resource_mut::<Self>() { gizmos.0.clear(); }
    }

    pub(crate) fn push(&mut self, line: ScriptGizmoLine) {
        if self.0.len() < MAX_LINES { self.0.push(line); }
    }
}
