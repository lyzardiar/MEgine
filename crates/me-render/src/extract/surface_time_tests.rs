use super::*;

#[test]
fn surface_time_tracks_simulation_across_views_and_paused_frames() {
    let mut world = World::new();
    world.insert_resource(ExtractedScene::default());
    world.insert_resource(AuthoritativeScene::default());
    let display = RuntimeDisplayTransforms::sample(&mut world, 0.5, &Default::default(), &Default::default());
    world.insert_resource(display);
    let mut schedule = me_ecs::Schedule::default();
    schedule.add_systems(extract_scene_system);
    schedule.run(&mut world);
    assert_eq!(world.resource::<ExtractedScene>().surface_time, 0.0);
    world.insert_resource(me_app::Time::default());
    for (dt, elapsed) in [(0.125, 0.125), (0.0, 0.125), (0.25, 0.375)] {
        world.resource_mut::<me_app::Time>().advance(dt);
        schedule.run(&mut world);
        assert_eq!(world.resource::<ExtractedScene>().surface_time, elapsed);
        assert_eq!(world.resource::<AuthoritativeScene>().0.as_ref().unwrap().surface_time, elapsed);
    }
}
