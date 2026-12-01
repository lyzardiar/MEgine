//! Authored flipbook Sprite references staged for all three targets.

use me_render::particle_2d_assets::particle_sprite_reference;
use me_render::sprite_assets::SpriteReference;
use me_scene::format::SerializedParticleSystem2D;

pub(super) fn active_particle_sprite_references(system: &SerializedParticleSystem2D) -> impl Iterator<Item = (Option<usize>, SpriteReference)> + '_ {
    let active = system.flipbook.is_active();
    let base = particle_sprite_reference(system);
    let use_base = !active && !base.is_empty();
    let frames = system.flipbook.frames.iter().enumerate().filter(move |(_, frame)| active && !frame.is_empty()).map(|(index, frame)| {
        (Some(index), SpriteReference { guid: frame.sprite_guid, path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id })
    });
    use_base.then_some((None, base)).into_iter().chain(frames)
}
