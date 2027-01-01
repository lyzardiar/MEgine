use super::{PrefabDiffError as Error, PrefabFieldValue as Value, mesh_textures};
use crate::{AnimationDriver2D, EntityRecord, UiTextOverflow, prefab_image_fill::PrefabImageFillField, prefab_particle_fields::PrefabParticleField};
use me_base::AssetGuid;
use me_base::normalize_material_guid;

type Read = fn(&EntityRecord) -> Result<Option<Value>, Error>;
type Write = fn(&mut EntityRecord, Option<&Value>) -> Result<(), Error>;

pub(super) struct Field {
    pub key: &'static str,
    pub read: Read,
    pub write: Write,
}

pub(super) struct Component {
    pub whole: Field,
    pub fields: &'static [Field],
    pub present: fn(&EntityRecord) -> bool,
    pub optional: bool,
}

pub(super) fn required(value: Option<&Value>) -> Result<&Value, Error> { value.ok_or(Error::RequiredValue) }

macro_rules! entity_field {
    ($key:literal => $member:ident) => {
        Field {
            key: $key,
            read: |record| Value::read(&record.$member),
            write: |record, value| { record.$member = required(value)?.decode()?; Ok(()) },
        }
    };
}

macro_rules! field {
    ($component:ident, $key:expr => $($member:ident).+) => {
        Field {
            key: $key,
            read: |record| record.$component.as_ref().map(|value| Value::new(&value.$($member).+)).transpose(),
            write: |record, value| {
                let value = required(value)?.decode()?;
                let component = record.$component.as_mut().ok_or(Error::ComponentMissing)?;
                component.$($member).+ = value;
                Ok(())
            },
        }
    };
}

macro_rules! sprite {
    ($component:ident) => {
        sprite!($component, "sprite" => sprite_guid, sprite_path, sprite_slice_id)
    };
    ($component:ident, $key:literal => $guid:ident, $path:ident, $slice:ident) => {
        Field {
            key: concat!(stringify!($component), ".", $key),
            read: |record| record.$component.as_ref().map(|value| {
                let identity = (value.$guid, value.$path.as_str(), value.$slice);
                Value::project(&identity, &asset_identity(identity))
            }).transpose(),
            write: |record, value| {
                let value = required(value)?.decode()?;
                let component = record.$component.as_mut().ok_or(Error::ComponentMissing)?;
                (component.$guid, component.$path, component.$slice) = value;
                Ok(())
            },
        }
    };
}

macro_rules! component {
    ($component:ident: $($member:ident),* $(,)?; $($special:expr),* $(,)?) => {
        Component {
            whole: Field {
                key: stringify!($component),
                read: |record| record.$component.as_ref().map(Value::new).transpose(),
                write: |record, value| { record.$component = value.map(Value::decode).transpose()?; Ok(()) },
            },
            fields: &[$(field!($component, concat!(stringify!($component), ".", stringify!($member)) => $member),)* $($special),*],
            present: |record| record.$component.is_some(),
            optional: true,
        }
    };
}

macro_rules! physics_collider_component {
    ($collider:ident, $path:ident: $($member:ident),* $(,)?) => {
        Component {
            whole: Field {
                key: stringify!($collider),
                read: |record| record.$collider.as_ref().map(|collider| {
                    let mut collider = collider.clone();
                    collider.material = normalize_material_guid(collider.material);
                    if record.$path.is_empty() {
                        Value::new(&collider)
                    } else {
                        Value::project(&(&collider, &record.$path), &collider)
                    }
                }).transpose(),
                write: |record, value| {
                    let (collider, path) = match value {
                        Some(value) => {
                            if let Ok((collider, path)) = value.decode::<(_, String)>() {
                                (Some(collider), path)
                            } else {
                                (Some(value.decode()?), String::new())
                            }
                        }
                        None => (None, String::new()),
                    };
                    (record.$collider, record.$path) = (collider, path);
                    Ok(())
                },
            },
            ..component!($collider: $($member),*;
                Field {
                    key: concat!(stringify!($collider), ".material"),
                    read: |record| record.$collider.as_ref().map(|collider| {
                        let material = normalize_material_guid(collider.material);
                        Value::project(&(material, &record.$path), &material)
                    }).transpose(),
                    write: |record, value| {
                        let value = required(value)?;
                        let (material, path) = if let Ok(binding) = value.decode::<(Option<AssetGuid>, String)>() {
                            binding
                        } else {
                            (value.decode()?, String::new())
                        };
                        record.$collider.as_mut().ok_or(Error::ComponentMissing)?.material = normalize_material_guid(material);
                        record.$path = path;
                        Ok(())
                    },
                }
            )
        }
    }
}

pub(super) const HEADER: &[Field] = &[
    entity_field!("name" => name), entity_field!("tag" => tag), entity_field!("active" => active),
    entity_field!("layer" => layer), entity_field!("is_static" => is_static),
    entity_field!("parent_id" => parent_id), entity_field!("sibling_index" => sibling_index),
    // A default-valued text field stored in a separate scene component.
    Field {
        key: "ui_text.overflow",
        read: |record| Value::read(&record.ui_text_overflow.unwrap_or_default()),
        write: |record, value| {
            record.ui_text_overflow = UiTextOverflow::canonical(value.map(Value::decode).transpose()?);
            Ok(())
        },
    },
];

const CORE: &[Component] = &[
    Component {
        whole: Field {
            key: "transform",
            read: |record| Value::read(&(record.translation, record.rotation, record.scale)),
            write: |record, value| { (record.translation, record.rotation, record.scale) = required(value)?.decode()?; Ok(()) },
        },
        fields: &[entity_field!("transform.translation" => translation), entity_field!("transform.rotation" => rotation), entity_field!("transform.scale" => scale)],
        present: |_| true,
        optional: false,
    },
    // Keep the public field key and legacy primitive values. A static asset and its
    // unresolved slot are one override, including when reverting the whole renderer.
    Component {
        whole: Field {
            key: "mesh",
            read: mesh_textures::read_mesh,
            write: mesh_textures::write_mesh,
        },
        ..component!(mesh: enabled, base_color, metallic, roughness, emissive, shading_model,
            alpha_cutoff, double_sided, transparent, cast_shadows, receive_shadows, dynamic_occlusion, normal_scale, uv_tiling, uv_offset;
            mesh_textures::ALBEDO, mesh_textures::NORMAL, mesh_textures::ORM, mesh_textures::EMISSION,
            Field {
                key: "mesh.mesh_id",
                read: |record| record.mesh.as_ref().map(|mesh| match &record.static_mesh_3d {
                    Some(binding) => Value::project(binding, &asset_identity((binding.model_guid, &binding.model_path, 0))),
                    None => Value::new(&mesh.mesh_id),
                }).transpose(),
                write: |record, value| {
                    let value = required(value)?;
                    let (id, binding) = match value.decode::<u32>() {
                        Ok(id) => (id, None),
                        Err(_) => (crate::skinning_3d::UNRESOLVED_MESH, Some(value.decode()?)),
                    };
                    if record.skinned_mesh_3d.is_some() && (binding.is_some() || id != crate::skinning_3d::UNRESOLVED_MESH) {
                        return Err(Error::InvalidValue("Use Rebind Model for Skinned Mesh".into()));
                    }
                    record.mesh.as_mut().ok_or(Error::ComponentMissing)?.mesh_id = id;
                    record.static_mesh_3d = binding;
                    Ok(())
                },
            })
    },
    Component {
        whole: Field {
            read: |record| record.mesh_surface_shader.as_ref().map(|binding| {
                let mut identity = binding.clone();
                if identity.guid.is_some() { identity.path.clear(); }
                Value::project(binding, &identity)
            }).transpose(),
            ..component!(mesh_surface_shader:;).whole
        },
        ..component!(mesh_surface_shader:;)
    },
    component!(audio_source: volume, pitch, looping, loop_region, priority, play_on_awake, spatial, min_distance, max_distance;
        Field {
            read: |record| record.audio_source.as_ref().map(|source| {
                let mut identity = source.clip.clone();
                if let me_audio::AudioClipRef::Asset { guid, path } = &mut identity && !guid.is_zero() { path.clear(); }
                Value::project(&source.clip, &identity)
            }).transpose(),
            ..field!(audio_source, "audio_source.clip" => clip)
        },
        // The output picker changes both together. A newly inherited custom group
        // must never mask a local built-in bus choice, or vice versa.
        Field {
            key: "audio_source.routing",
            read: |record| record.audio_source.as_ref().map(|source| {
                Value::project(&(source.bus, &source.output_group), &(source.bus, source.output_group.as_ref().map(|group| group.id)))
            }).transpose(),
            write: |record, value| {
                let source = record.audio_source.as_mut().ok_or(Error::ComponentMissing)?;
                (source.bus, source.output_group) = required(value)?.decode()?;
                Ok(())
            },
        }),
    component!(audio_listener: enabled;),
    component!(camera: projection, orthographic_size, clear_flags, pixel_perfect_2d, fov_y_degrees, near, far, clear_color, active;),
    component!(camera_follow_2d: enabled, target, offset, dead_zone, damping, snap_on_start, on_target_changed,
        teleport_distance, bounds_enabled, bounds_min, bounds_max, bounds_shape, bounds_vertices;),
    component!(virtual_camera_2d: enabled, priority, orthographic_size;),
    component!(virtual_camera_rig_2d: enabled, cameras, blend_ticks;),
    component!(camera_stack_2d: enabled, base_layer_mask, overlays;),
    component!(lod_group: local_center, local_diameter, levels, fade_mode;),
    component!(dir_light: color, intensity, cast_shadows, shadow_strength, shadow_distance, shadow_bias, shadow_normal_bias;),
    component!(spot_light: enabled, color, intensity, range, inner_angle_deg, outer_angle_deg, cast_shadows, shadow_bias, shadow_near;),
    component!(point_light: color, intensity, range;),
    component!(sprite: enabled, draw_mode, tile_mode, size, color, flip_x, flip_y, sorting_layer, order_in_layer, light_mode, mask_interaction;
        sprite!(sprite),
        Field {
            key: "sprite.adaptive_threshold",
            read: |record| record.sprite.as_ref().map(|sprite| Value::new(&sprite.effective_adaptive_threshold())).transpose(),
            write: |record, value| {
                let value = required(value)?.decode()?;
                let sprite = record.sprite.as_mut().ok_or(Error::ComponentMissing)?;
                sprite.adaptive_threshold = me_base::sprite_geometry::effective_adaptive_threshold(value);
                Ok(())
            },
        }),
    component!(sprite_skin_2d: enabled; super::sprite_bindings::BINDING),
    component!(shared_sprite_skeleton_2d: ; super::sprite_bindings::LIBRARY),
    super::sprite_bindings::IK,
    component!(sprite_shape_2d: enabled, control_points, spline_detail_tolerance, is_closed, end_cap_mode, end_cap_length,
        collider_sync, collider_simplify_tolerance, fill_enabled, fill_color, fill_pixels_per_unit_scale, fill_uv_offset,
        edge_enabled, edge_color, edge_width, edge_offset, edge_uv_mode, miter_limit, sorting_layer, order_in_layer, light_mode;
        sprite!(sprite_shape_2d, "fill_sprite" => fill_sprite_guid, fill_sprite_path, fill_sprite_slice_id),
        sprite!(sprite_shape_2d, "edge_sprite" => edge_sprite_guid, edge_sprite_path, edge_sprite_slice_id)),
    component!(line_renderer_2d: enabled, points, closed, width, color, sorting_layer, order_in_layer;),
    component!(trail_renderer_2d: enabled, min_sample_distance, lifetime_seconds, teleport_distance, head_width, tail_width, head_color, tail_color, max_samples, sorting_layer, order_in_layer;),
    component!(sorting_group: enabled, sorting_layer, order_in_layer, sort_at_root;),
    component!(sprite_mask_2d: enabled, sprite_guid, sprite_path, sprite_slice_id, alpha_cutoff, flip_x, flip_y, range_enabled;
        field!(sprite_mask_2d, "sprite_mask_2d.lower.sorting_layer" => lower.sorting_layer), field!(sprite_mask_2d, "sprite_mask_2d.lower.order_in_layer" => lower.order_in_layer),
        field!(sprite_mask_2d, "sprite_mask_2d.upper.sorting_layer" => upper.sorting_layer), field!(sprite_mask_2d, "sprite_mask_2d.upper.order_in_layer" => upper.order_in_layer)),
    component!(rigid_body_2d: enabled, kind, gravity_scale, linear_damping, angular_damping, linear_velocity, angular_velocity, lock_rotation, ccd_enabled, can_sleep, interpolation;),
    super::authoring_2d::ONE_WAY,
    component!(fixed_joint_2d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b, reference_angle_deg;),
    component!(hinge_joint_2d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        reference_angle_deg, use_limits, limits, use_motor, motor;),
    component!(distance_joint_2d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        auto_configure_distance, distance, max_distance_only;),
    component!(spring_joint_2d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        auto_configure_distance, rest_length, stiffness, damping, spring_model;),
    component!(prismatic_joint_2d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        local_axis, reference_angle_deg, use_limits, limits, use_motor, motor;),
    component!(rigid_body_3d: enabled, kind, gravity_scale, linear_damping, angular_damping, linear_velocity, angular_velocity, lock_rotation, ccd_enabled, can_sleep;),
    component!(collider_3d: enabled, shape, offset, friction, restitution, density, is_sensor, collision_mask;),
    component!(physics_combine_3d: friction, restitution;),
    component!(collider_geometry_3d: ; Field {
        key: "collider_geometry_3d.shape",
        read: |record| record.collider_geometry_3d.as_ref().map(Value::new).transpose(),
        write: |record, value| { record.collider_geometry_3d = Some(required(value)?.decode()?); Ok(()) },
    }),
    component!(character_controller_3d: enabled, up, skin_width, slide, slope_limit_degrees, step_height, step_min_width, snap_to_ground;),
    component!(collider_material_3d: ; Field {
        key: "collider_material_3d.path",
        read: |record| record.collider_material_3d.as_ref().map(|material| Value::new(&material.path)).transpose(),
        write: |record, value| {
            let path: String = required(value)?.decode()?;
            let binding = record.collider_material_3d.as_mut().ok_or(Error::ComponentMissing)?;
            if binding.path != path { binding.path = path; binding.resolved = None; }
            Ok(())
        },
    }),
    component!(fixed_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b, reference_rotation;),
    component!(hinge_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        local_axis_a, local_axis_b, reference_angle_deg, use_limits, limits, use_motor, motor;),
    component!(distance_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        auto_configure_distance, distance, max_distance_only;),
    component!(spring_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        auto_configure_distance, rest_length, stiffness, damping, spring_model;),
    component!(prismatic_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor, local_anchor_a, local_anchor_b,
        local_axis_a, local_axis_b, reference_angle_deg, use_limits, limits, use_motor, motor;),
    component!(configurable_joint_3d: enabled, connected_body, collide_connected, auto_configure_connected_anchor,
        local_anchor_a, local_anchor_b, local_axis_a, local_secondary_axis_a, local_axis_b, local_secondary_axis_b,
        x_motion, y_motion, z_motion, angular_x_motion, angular_y_motion, angular_z_motion,
        linear_limit_x, linear_limit_y, linear_limit_z, angular_limit_x, angular_limit_y, angular_limit_z,
        target_position, target_velocity, target_rotation_deg, target_angular_velocity_deg,
        x_drive, y_drive, z_drive, angular_x_drive, angular_y_drive, angular_z_drive,
        limit_stiffness, limit_damping, break_force, break_torque;),
    physics_collider_component!(collider_2d, collider_2d_material_path: enabled, shape, offset, friction, restitution, density, is_sensor, collision_mask),
    component!(surface_effector_2d: enabled, speed, affect_layers;),
    component!(constant_force_2d: enabled, world_force, local_force, torque;),
    component!(buoyancy_effector_2d: enabled, surface_offset, density, linear_drag, angular_drag, affected_layers;),
    component!(relative_joint_2d: enabled, connected_body, auto_configure_offset, linear_offset, angular_offset_deg,
        max_force, max_torque, correction_factor, collide_connected;),
    component!(area_directional_force_2d: enabled, direction_degrees, force_newtons, affected_layers;),
    component!(composite_collider_2d: enabled, friction, restitution, collision_mask;),
    component!(composite_member_2d: group;),
    Component { whole: super::authoring_2d::LIGHT_WHOLE,
        ..component!(light_2d: enabled, kind, color, intensity, target_sorting_layers, inner_radius, outer_radius, falloff_exponent, shadows_enabled, shadow_strength,
            inner_angle_deg, outer_angle_deg, shape_vertices, falloff_distance, shadow_softness, global_normal_dir; super::authoring_2d::LIGHT) },
    component!(shadow_caster_2d: enabled, shape, self_shadows, target_sorting_layers;),
    component!(particle_system_2d: enabled, play_on_awake, duration, looping, prewarm, rate_per_second, bursts, max_particles, ring_buffer, shape, direction_degrees,
        start_speed, lifetime, acceleration, start_size, size_curve, start_color, color_gradient, seed, simulation_space, sorting_layer,
        order_in_layer, sort_mode, blend_mode, light_mode, trigger_only, simulation_backend; sprite!(particle_system_2d),
        field!(particle_system_2d, crate::particle_references::COLLISION => sub_emitters.on_collision),
        field!(particle_system_2d, crate::particle_references::LIFETIME => sub_emitters.on_lifetime_end),
        field!(particle_system_2d, PrefabParticleField::Collision.key() => collision),
        field!(particle_system_2d, PrefabParticleField::Flipbook.key() => flipbook),
        field!(particle_system_2d, PrefabParticleField::Noise.key() => noise),
        field!(particle_system_2d, PrefabParticleField::LimitVelocity.key() => limit_velocity),
        field!(particle_system_2d, PrefabParticleField::Trails.key() => trails)),
    component!(particle_system_3d: enabled, play_on_awake, looping, duration, seed, rate_per_second, bursts, direction, start_speed, lifetime,
        start_size, color_gradient, size_curve, blend_mode, max_particles, shape, spread_degrees, simulation_space, gravity, simulation_backend; sprite!(particle_system_3d)),
    component!(particle_modules_3d: mesh_guid, mesh_path, render_mesh, stretch, collision, flipbook;),
    component!(rig_3d: layers, root_motion, two_bone_ik, constraints, foot_ik;),
    component!(ragdoll_3d: enabled, start_as_ragdoll, default_mass_per_bone, capsule_radius_ratio, cone_half_angle_deg,
        twist_min_angle_deg, twist_max_angle_deg, blend_out_duration, linear_damping, angular_damping, friction, excluded_bones;),
    component!(decal_projector: enabled, size, albedo_path, normal_path, orm_path, base_color, opacity, fade_angle, normal_strength, roughness, metallic, channel_mask, blend_mode, sort_order;),
    component!(reflection_probe: enabled, mode, refresh_mode, time_slicing, resolution, radius, box_projection, box_size, blend_distance, importance, near_clip, far_clip, slot;),
    component!(water_surface_3d: enabled, shallow_color, deep_color, depth_fade_distance, wave_speed, wave_scale, wave_amplitude,
        normal_strength, refraction_strength, fresnel_power, specular_roughness, foam_depth, foam_color, plane_size, subdivisions;),
    component!(foliage_sway_3d: enabled, bend_amplitude, flutter_amplitude, height_pivot_y, phase_offset;),
    component!(instanced_foliage_3d: enabled, instances;),
    component!(advanced_pbr_3d: clearcoat, clearcoat_roughness, clearcoat_normal_tex, subsurface_color, subsurface_strength, subsurface_wrap, subsurface_thickness, anisotropy, anisotropy_rotation;),
    component!(morph_targets_3d: names, weights, default_weights;),
    component!(humanoid_avatar_3d: auto_mapped, bone_names, source_model_guid, source_model_path;),
    component!(timeline_director: asset_guid, asset_path, play_on_awake, speed, wrap_mode_override, bindings;),
    component!(terrain_3d: enabled, size_x, size_z, max_height, resolution, max_lod_depth, lod_distance_scale, skirt_depth, cast_shadows, receive_shadows, collision_enabled, revision, layers, heights, splat_weights, foliage_prototypes, foliage_instances;),
    component!(baked_lightmap_3d: enabled, slice, uv_scale, uv_offset, intensity, mode;),
    component!(behavior_tree_3d: enabled, tick_interval_secs, asset_guid, asset_path, inline_tree, blackboard_overrides;),
    component!(ai_perception_3d: enabled, config, los_layer_mask;),
    component!(ai_stimulus_3d: enabled, team_id, visible, visibility_multiplier, noise_radius, noise_loudness, target_offset;),
    component!(vehicle_3d: enabled, wheels, engine_force_max, brake_force_max, handbrake_force_max, max_steer_angle_deg, ackermann_factor, anti_roll_stiffness, max_speed_mps, downforce_coeff, query_layer_mask, throttle, brake, steer, handbrake;),
    component!(cloth_3d: enabled, width, height, columns, rows, pin_mode, custom_pins, mass_per_vertex, stretch_compliance, bend_compliance, damping, substeps, gravity_scale, wind_velocity, wind_turbulence, collision_margin, collide_with_scene, ground_plane_y, base_color, metallic, roughness, double_sided, cast_shadows;),
    component!(soft_body_3d: enabled, shape, total_mass, stretch_compliance, volume_compliance, damping, substeps, gravity_scale, friction, restitution, collision_margin, collide_with_scene, ground_plane_y, pinned_vertices, base_color, metallic, roughness, cast_shadows;),
    component!(network_object_3d: enabled, net_id, owner_peer, authority, sync_interval_secs, replicate_props;),
    component!(network_transform_3d: enabled, sync_position, sync_rotation, sync_scale, interpolate, interpolation_delay_secs, predict_owner, reconciliation_threshold, position_threshold, rotation_threshold_deg;),
    component!(render_target_layers_3d: mask;),
    component!(post_process_volume_3d: enabled, is_global, shape, blend_distance, weight, priority, exposure_ev, bloom_intensity, color_grading, vignette;),
    component!(grid_2d: layout, cell_size;),
    physics_collider_component!(tilemap_collider_2d, tilemap_collider_2d_material_path: enabled, geometry_mode, offset, friction, restitution, is_sensor, collision_mask),
    component!(tilemap: enabled, sorting_layer, order_in_layer, color, light_mode; TILE_CELLS),
    component!(timeline_player: duration, looping, curve_mode, translation_keys, rotation_keys, scale_keys, key_curves;),
    component!(animator_controller: controller_name, entry_pos, any_state_pos, exit_pos, default_state, states, transitions,
        parameters, sub_state_machine_2d, override_layer_2d, layers_3d, sub_state_machine_3d;),
    component!(animation_player_2d: enabled, play_on_awake, speed; ANIMATION_DRIVER),
];

const CANVAS: &[Component] = &[
    component!(rect_transform: anchor_min, anchor_max, pivot, anchored_position, size_delta, rotation_degrees;),
    component!(ui_canvas: render_mode, sorting_order, pixel_perfect, scale_mode, reference_resolution, match_width_or_height, scale_factor,
        fallback_screen_dpi, default_sprite_dpi, reference_pixels_per_unit,
        camera_binding, plane_distance, world_pixels_per_unit, first_selected, send_navigation_events;),
    component!(canvas_renderer: cull_transparent_mesh, maskable;),
    component!(canvas_scaler: scale_mode, reference_resolution, match_width_or_height, scale_factor,
        fallback_screen_dpi, default_sprite_dpi, reference_pixels_per_unit;),
    component!(camera_target_texture: ;
        Field {
            key: "camera_target_texture.target",
            read: |record| record.camera_target_texture.as_ref().map(|camera| render_texture_value(&camera.target())).transpose(),
            write: |record, value| {
                record.camera_target_texture.as_mut().ok_or(Error::ComponentMissing)?.set_target(required(value)?.decode()?);
                Ok(())
            },
        }),
    Component { whole: super::image_alpha::IMAGE, ..component!(ui_image: draw_mode, color, preserve_aspect, corner_radius, clip_children, raycast_target, raycast_padding, fill_center, flip_x, flip_y;
        sprite!(ui_image), super::image_alpha::THRESHOLD, super::image_alpha::GRADIENT, super::image_alpha::MULTIPLIER,
        Field {
            key: "ui_image.render_texture",
            read: |record| record.ui_image.as_ref().map(|image| render_texture_value(&image.render_texture())).transpose(),
            write: |record, value| {
                record.ui_image.as_mut().ok_or(Error::ComponentMissing)?.set_render_texture(required(value)?.decode()?);
                Ok(())
            },
        },
        field!(ui_image, PrefabImageFillField::Method.key() => fill.method), field!(ui_image, PrefabImageFillField::Origin.key() => fill.origin),
        field!(ui_image, PrefabImageFillField::Amount.key() => fill.amount), field!(ui_image, PrefabImageFillField::Clockwise.key() => fill.clockwise)) },
    component!(ui_raw_image: texture, uv_rect, tint, raycast_target, preserve_aspect, raycast_padding;),
    Component { whole: super::text_style::TEXT, ..component!(ui_text: text, font_size, auto_size, line_height_scale, color, h_align, v_align, wrap,
        raycast_target, raycast_padding, rich_text, underline, strikethrough, inline_sprites_enabled, inline_sprite_bindings, override_color_tags,
        render_mode, sdf_dilation, sdf_softness, character_spacing, word_spacing, paragraph_spacing,
        sdf_outline_color, sdf_outline_width, sdf_underlay_color, sdf_underlay_offset, sdf_underlay_softness;
        super::text_style::GRADIENT, super::canvas_assets::FONT, super::canvas_assets::FALLBACK_FONTS) },
    component!(localized_text: enabled, table, entry_id, key, params;),
    component!(ui_text_links: interactable, underline, underline_thickness, normal_color, hovered_color, pressed_color, disabled_color, on_link_click;),
    super::graphic_effects::SHADOW,
    super::graphic_effects::OUTLINE,
    component!(ui_safe_area: enabled, apply_left, apply_right, apply_top, apply_bottom;),
    component!(ui_tooltip: enabled, text, delay_ms, anchor_mode, preferred_side, offset, follow_cursor, max_width, show_when_disabled;),
    component!(ui_button: interactable, normal_color, hovered_color, focused_color, pressed_color, disabled_color, on_click, transition, fade_duration, color_multiplier, extra_clicks; super::canvas_assets::BUTTON_SPRITES),
    component!(ui_rect_mask_2d: enabled, padding, softness;),
    component!(ui_mask: enabled, show_mask_graphic, alpha_cutoff;),
    component!(ui_canvas_group: alpha, interactable, blocks_raycasts, ignore_parent_groups;),
    component!(ui_scroll_rect: enabled, viewport, content, horizontal, vertical, movement_type, elasticity, inertia, deceleration_rate, scroll_sensitivity, drag_threshold_px, normalized_position;),
    component!(navmesh_surface_3d: enabled, agent_type_id, settings, asset_guid, asset_path;),
    super::nav_link::COMPONENT,
    super::nav_obstacle::COMPONENT,
    super::nav_agent::COMPONENT,
    component!(ui_virtual_list: enabled, scroll_rect, row_template, item_count, row_height, row_spacing, padding, overscan_rows, max_pool_extra, on_bind_row;),
    component!(ui_scrollbar: interactable, axis, handle_rect, scroll_rect, value, size;),
    component!(ui_progress_bar: enabled, min_value, max_value, value, display_value, smooth_speed, direction, fill_color, background_color, fill_rect, label_text, label_format;),
    component!(ui_input_field: interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
        normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, edit_style;),
    component!(ui_navigation: mode, select_on_up, select_on_down, select_on_left, select_on_right, wrap_around;),
    component!(ui_event_trigger: click_to_focus, pointer_enter, pointer_exit, pointer_click, focus_gained, focus_lost;),
    component!(layout_group: enabled, padding, child_alignment, kind;),
    component!(layout_element: ignore_layout, min_width, min_height, preferred_width, preferred_height, flexible_width, flexible_height, layout_priority;),
    component!(content_size_fitter: enabled, horizontal_fit, vertical_fit;),
    super::aspect_ratio::FITTER,
    component!(ui_slider: interactable, direction, min_value, max_value, whole_numbers, value, step_size, fill_rect, handle_rect,
        target_graphic, normal_color, hovered_color, pressed_color, focused_color, disabled_color, on_value_changed;),
    component!(ui_toggle: interactable, is_on, group, graphic, target_graphic, normal_color, hovered_color, pressed_color, focused_color,
        disabled_color, on_value_changed, transition; super::canvas_assets::TOGGLE_SPRITES, super::canvas_assets::TOGGLE_ON_SPRITES),
    component!(ui_toggle_group: enabled, allow_switch_off;),
    component!(ui_drag_source: enabled, interactable, channel, payload_tag, payload_quantity, drag_threshold_px, scroll_conflict_policy,
        preview_mode, preview_entity, preview_alpha, preview_offset, on_drag_event;),
    component!(ui_drop_zone: enabled, interactable, accepted_channels, allow_self_drop, target_graphic, normal_color,
        hover_accept_color, hover_reject_color, disabled_color, on_drop_event;),
    component!(ui_dropdown: interactable, value, placeholder_text, max_visible_items, item_height, caption_text, caption_image, target_graphic,
        normal_color, hovered_color, pressed_color, focused_color, disabled_color, on_value_changed; DROPDOWN_OPTIONS),
];

pub(super) fn components() -> impl Iterator<Item = &'static Component> { CORE.iter().chain(CANVAS) }

pub(super) fn field(key: &str) -> Option<&'static Field> {
    static FIELDS: std::sync::LazyLock<std::collections::HashMap<&str, &Field>> = std::sync::LazyLock::new(|| {
        HEADER.iter().chain(components().flat_map(|component| std::iter::once(&component.whole).chain(component.fields)))
            .map(|field| (field.key, field)).collect()
    });
    FIELDS.get(key).copied()
}

fn render_texture_value(reference: &me_asset::RenderTextureRef) -> Result<Value, Error> {
    Value::project(reference, &asset_identity((reference.guid, reference.path.as_str(), 0)))
}

pub(super) fn asset_identity((guid, path, slice): (Option<AssetGuid>, &str, u32)) -> (Option<AssetGuid>, &str, u32) {
    let guid = guid.filter(|guid| !guid.is_zero());
    (guid, if guid.is_some() { "" } else { path }, slice)
}

const ANIMATION_DRIVER: Field = Field {
    key: "animation_player_2d.driver",
    read: |record| record.animation_player_2d.as_ref().map(|player| {
        let mut canonical = player.driver.clone();
        match &mut canonical {
            AnimationDriver2D::Timeline(asset) if !asset.guid.is_zero() => asset.path.clear(),
            AnimationDriver2D::Animator(asset) if !asset.guid.is_zero() => asset.path.clear(),
            _ => {}
        }
        Value::project(&player.driver, &canonical)
    }).transpose(),
    write: |record, value| {
        let value = required(value)?.decode()?;
        record.animation_player_2d.as_mut().ok_or(Error::ComponentMissing)?.driver = value;
        Ok(())
    },
};

const DROPDOWN_OPTIONS: Field = Field {
    key: "ui_dropdown.options",
    read: |record| record.ui_dropdown.as_ref().map(|dropdown| {
        let mut canonical = dropdown.options.clone();
        for option in &mut canonical {
            option.sprite_guid = option.sprite_guid.filter(|guid| !guid.is_zero());
            if option.sprite_guid.is_some() { option.sprite_path.clear(); }
        }
        Value::project(&dropdown.options, &canonical)
    }).transpose(),
    write: |record, value| {
        let value = required(value)?.decode()?;
        record.ui_dropdown.as_mut().ok_or(Error::ComponentMissing)?.options = value;
        Ok(())
    },
};

const TILE_CELLS: Field = Field {
    key: "tilemap.cells",
    read: |record| record.tilemap.as_ref().map(|map| {
        map.validate().map_err(Error::InvalidValue)?;
        let mut map = map.clone();
        map.canonicalize();
        let guids = map.tiles.iter().map(|tile| tile.tile_guid).collect::<Vec<_>>();
        Value::project(&(&map.tiles, &map.chunks), &(guids, &map.chunks))
    }).transpose(),
    write: |record, value| {
        let cells = required(value)?.decode()?;
        let map = record.tilemap.as_mut().ok_or(Error::ComponentMissing)?;
        (map.tiles, map.chunks) = cells;
        map.validate().map_err(Error::InvalidValue)?;
        map.canonicalize();
        Ok(())
    },
};
