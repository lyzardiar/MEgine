use super::EntityRecord;

pub(super) fn needs_mask_normalization(record: &EntityRecord) -> bool {
    let masks = [record.light_2d.as_ref().map(|light| &light.target_sorting_layers),
        record.shadow_caster_2d.as_ref().map(|caster| &caster.target_sorting_layers)];
    masks.into_iter().flatten().any(|mask| *mask != mask.canonicalized())
}

pub(super) fn normalize_layer_masks(record: &mut EntityRecord) {
    if let Some(light) = &mut record.light_2d { light.target_sorting_layers = light.target_sorting_layers.canonicalized(); }
    if let Some(caster) = &mut record.shadow_caster_2d { caster.target_sorting_layers = caster.target_sorting_layers.canonicalized(); }
}
