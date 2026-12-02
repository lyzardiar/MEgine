//! Shared fixed-step accounting. A viewport opts into a clock explicitly.

use me_app::{App, Stage, Time};
use me_asset::TileAnimationClock;
use me_ecs::{ResMut, Resource, World, bevy_ecs};

#[derive(Resource)]
struct RuntimeTileClock(TileAnimationClock);

/// Register once per host App. Edit-only schedules never advance this clock.
pub fn register_tile_animation_clock(app: &mut App) {
    if app.world.contains_resource::<RuntimeTileClock>() { return; }
    let fixed_dt = app.world.resource::<Time>().fixed_step_seconds().max(1e-4);
    app.insert_resource(RuntimeTileClock(TileAnimationClock { completed_steps: 0, fixed_dt }))
        .add_systems(Stage::FixedUpdate, count_tile_animation_step);
}

fn count_tile_animation_step(mut clock: ResMut<RuntimeTileClock>) {
    clock.0.completed_steps = clock.0.completed_steps.saturating_add(1);
}

/// Start a new run at F0 with the host's current configured fixed-step duration.
pub fn reset_tile_animation_clock(world: &mut World) {
    let fixed_dt = world.resource::<Time>().fixed_step_seconds().max(1e-4);
    if let Some(mut clock) = world.get_resource_mut::<RuntimeTileClock>() {
        clock.0 = TileAnimationClock { completed_steps: 0, fixed_dt };
    }
}

pub fn tile_animation_clock(world: &World) -> TileAnimationClock {
    world.get_resource::<RuntimeTileClock>().map_or_else(TileAnimationClock::default, |clock| clock.0)
}
