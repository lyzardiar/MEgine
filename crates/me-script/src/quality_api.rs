use bevy_ecs::prelude::Resource;
use me_project::quality_settings::ProjectQualitySettings;

/// Active quality preset table for the current Play or Player session.
#[derive(Clone, Debug, PartialEq, Resource)]
pub struct QualityRuntime(pub ProjectQualitySettings);
