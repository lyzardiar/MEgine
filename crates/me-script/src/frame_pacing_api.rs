use bevy_ecs::prelude::Resource;
use me_project::frame_pacing::ProjectFramePacing;

/// The requested presentation settings for the current player session.
#[derive(Clone, Copy, Resource)]
pub struct FramePacingRuntime(pub ProjectFramePacing);
