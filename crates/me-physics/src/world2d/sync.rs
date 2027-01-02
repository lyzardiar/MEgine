//! Reconcile ECS bodies, collider geometry and surface data before a step or preview.
use super::*;

impl PhysicsWorld2D {
    pub(super) fn cleanup(&mut self, world: &World, active: &HashSet<Entity>, events: &mut PhysicsEvents2D) {
        let mut removed = std::mem::take(&mut self.scratch.removed);
        removed.clear();
        removed.extend(self.orders.keys().copied().filter(|entity| !active.contains(entity) && !self.composites.contains_group(*entity)));
        me_base::sort::sort_by_key(&mut removed, |entity| order_key(&self.orders, *entity));
        for &entity in &removed {
            self.ignored_collisions.revoke(entity);
            self.remove_body_and_colliders(world, entity, events);
            if world.get::<Collider2D>(entity).is_none() { self.edge_cache.remove(&entity); }
            if world.get_entity(entity).is_err() {
                self.diagnostics.retain(|(owner, _)| *owner != entity);
                self.polygon_cache.remove(&entity);
                self.polygon_diagnostic_counts.remove(&entity);
                self.edge_diagnostic_counts.remove(&entity);
            }
            self.scratch.pruned_orders.push(entity);
        }
        self.scratch.removed = removed;
    }

    fn remove_body_and_colliders(&mut self, world: &World, entity: Entity, events: &mut PhysicsEvents2D) {
        if let Some(bindings) = self.entity_to_colliders.remove(&entity) {
            for binding in bindings.into_values() {
                self.remove_collider(world, binding.handle, None, events);
            }
        }
        if let Some(binding) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&binding.handle);
            self.script_forces.remove(&binding.handle);
            self.rigid_body_set.remove(binding.handle, &mut self.island_manager, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, true);
        }
    }

    pub(super) fn remove_collider(&mut self, world: &World, handle: ColliderHandle, replacement: Option<ColliderSlot>, events: &mut PhysicsEvents2D) {
        let owner = self.collider_to_entity.remove(&handle).unwrap();
        if owner.is_sensor {
            self.sensor_count = self.sensor_count.saturating_sub(1);
        }
        self.polygon_colliders.remove(&handle);
        self.edge_colliders.remove(&handle);
        self.changed_sensors.remove(&handle);
        self.one_way.colliders.remove(&handle);
        self.one_way.dirty_colliders.remove(&handle);
        self.surface_effectors.remove(handle);
        let composite = self.composite_colliders.remove(&handle).is_some();
        let touches_composite = self.overlaps.has_neighbor(handle, |other| self.composite_colliders.contains_key(&other) || self.composites.retired.contains(&other));
        let consumed = owner.slot == ColliderSlot::Single && self.composites.consumes(owner.entity);
        if (composite || touches_composite || consumed) && self.overlaps.has_collider(handle) {
            self.composites.retired.insert(handle);
        } else if let Some(slot) = replacement.filter(|_| self.overlaps.has_collider(handle)) {
            // The solver can report contact on the replacement in this substep.
            self.replaced_colliders.push(ColliderReplacement { handle, owner, slot });
        } else {
            self.overlaps.remove_collider(handle, world, &self.orders, events);
        }
        if let Some(parent) = self.collider_set[handle].parent() {
            self.mark_mass_properties_dirty(parent);
        }
        self.collider_set.remove(handle, &mut self.island_manager, &mut self.rigid_body_set, &mut self.soft_body_set, true);
    }

    pub(super) fn sync_body(&mut self, world: &World, entity: Entity, config: Option<RigidBody2D>, frame: TransformFrame, events: &mut PhysicsEvents2D) -> Option<RigidBodyHandle> {
        let config = config.filter(|config| config.enabled);
        if let Some(binding) = self.entity_to_body.get(&entity) {
            if let Some(config) = config.filter(|config| config.kind == binding.config.kind) {
                let config = with_solver_config(config, config.sanitized());
                let binding = self.entity_to_body.get_mut(&entity).unwrap();
                binding.track_display_config(config);
                if config != binding.config {
                    update_body(&mut self.rigid_body_set[binding.handle], config, binding.config);
                    if binding.frozen.is_some() { freeze_body(&mut self.rigid_body_set[binding.handle]); }
                    binding.config = config;
                }
                return Some(binding.handle);
            }
            self.remove_body_and_colliders(world, entity, events);
        }
        let config = config?;
        let config = with_solver_config(config, config.sanitized());
        let builder = match config.kind {
            BodyKind::Fixed => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::KinematicPosition => RigidBodyBuilder::kinematic_position_based(),
        };
        let mut body = builder.pose(frame.pose).build();
        update_body(&mut body, config, RigidBody2D::default());
        if config.kind == BodyKind::Dynamic {
            body.set_linvel(Vec2::from_array(config.linear_velocity), true);
            if !config.lock_rotation {
                body.set_angvel(config.angular_velocity, true);
            }
        }
        let handle = self.rigid_body_set.insert(body);
        self.entity_to_body.insert(entity, BodyBinding { handle, config, observed_pose: frame.pose, frozen: None, display: BodyDisplayHistory::default(), point_velocity: None, mass_properties_dirty: true, last_collider_count: 0 });
        self.body_to_entity.insert(handle, entity);
        Some(handle)
    }

    pub(super) fn sync_colliders(&mut self, world: &World, entity: Entity, frame: TransformFrame, matrix: Mat4, parent: Option<RigidBodyHandle>,
        outline: Option<(crate::colliders2d::Geometry, Vec2)>, events: &mut PhysicsEvents2D,
    ) {
        let layer = world.get::<SceneLayer>(entity).map_or(0, |layer| layer.0.min(31));
        let group = 1u32 << layer;
        let layer_mask = world.get_resource::<crate::PhysicsLayerMatrix>().map_or(u32::MAX, |matrix| matrix.layers_2d[usize::from(layer)]);
        let body_enabled = step::body_enabled(world, entity);
        let computed = world.get::<ComputedTileColliderChunks2D>(entity);
        let collider = world.get::<Collider2D>(entity).filter(|_| !self.composites.consumes(entity));
        let mut specs = std::mem::take(&mut self.scratch.collider_specs);
        // Resolve once per component during normal publication. Compare the actual
        // values even when the registry was replaced by another with the same revision.
        collider_specs_into(frame, matrix, parent.is_some(), group, collider,
            world.get::<TilemapCollider2D>(entity).copied(), computed, outline,
            world.get_resource::<crate::PhysicsMaterial2DRegistry>(), &mut specs);
        if specs.is_empty() && !self.entity_to_colliders.contains_key(&entity) {
            self.scratch.collider_specs = specs;
            return;
        }
        let mut wake = std::mem::take(&mut self.scratch.wake);
        let mut seen = std::mem::take(&mut self.scratch.seen_slots);
        let mut stale = std::mem::take(&mut self.scratch.stale_slots);
        wake.clear();
        seen.clear();
        stale.clear();

        // Fast in-place update path: avoid removing & re-inserting `entity_to_colliders`
        // when every slot already exists with matching parent and geometry.
        let all_in_place = self.entity_to_colliders.get(&entity).is_some_and(|current| {
            current.len() == specs.len()
                && specs.iter().all(|(slot, spec)| {
                    current.get(slot).is_some_and(|binding| {
                        self.collider_set[binding.handle].parent() == parent
                            && binding.spec.geometry.matches(&spec.geometry)
                    })
                })
        });
        if all_in_place {
            let mut hooks_dirty = Vec::new();
            let mut contact_wake = Vec::new();
            let mut mass_dirty = false;
            let current = self.entity_to_colliders.get_mut(&entity).unwrap();
            for (slot, mut spec) in specs.drain(..) {
                spec.surface = spec.surface.with_layer_mask(layer_mask);
                let binding = current.get_mut(&slot).unwrap();
                let handle = binding.handle;
                let pose_dirty = pose_changed(binding.spec.pose, spec.pose);
                let surface_dirty = binding.spec.surface != spec.surface;
                let owner = self.collider_to_entity.get_mut(&handle).unwrap();
                let body_enabled_changed = owner.body_enabled != body_enabled;
                let sensor_changed = owner.is_sensor != spec.surface.sensor;
                owner.body_enabled = body_enabled;
                if pose_dirty || surface_dirty || body_enabled_changed {
                    let mut contact_dirty = false;
                    let collider = &mut self.collider_set[handle];
                    if surface_dirty {
                        let groups_dirty = spec.surface.groups() != collider.collision_groups();
                        contact_dirty = spec.surface.apply(collider) || groups_dirty;
                        owner.group = group;
                        if sensor_changed {
                            collider.set_sensor(spec.surface.sensor);
                            collider.set_active_collision_types(spec.surface.collision_types());
                            owner.is_sensor = spec.surface.sensor;
                            owner.sensor_generation += 1;
                            if spec.surface.sensor {
                                self.sensor_count += 1;
                            } else {
                                self.sensor_count = self.sensor_count.saturating_sub(1);
                            }
                            self.changed_sensors.insert(handle);
                        }
                        binding.spec.surface = spec.surface;
                        mass_dirty = true;
                    }
                    if body_enabled_changed || sensor_changed && parent.is_none_or(|parent| self.rigid_body_set[parent].is_fixed()) {
                        crate::colliders2d::refresh_pair_filters(collider);
                    }
                    if pose_dirty {
                        if parent.is_some() {
                            collider.set_position_wrt_parent(spec.pose);
                            mass_dirty = true;
                        } else {
                            collider.set_position(spec.pose);
                        }
                        binding.spec.pose = spec.pose;
                        if !self.queries_full_refresh {
                            if self.dirty_aabb_handles.len() >= self.collider_set.len().max(64) {
                                self.queries_full_refresh = true;
                                self.dirty_aabb_handles.clear();
                            } else {
                                self.dirty_aabb_handles.push(handle);
                            }
                        }
                        self.queries_dirty = true;
                    }
                    if contact_dirty {
                        contact_wake.push(handle);
                    }
                    if body_enabled_changed {
                        hooks_dirty.push(handle);
                    }
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry
                    && !matches!(&binding.spec.geometry, crate::colliders2d::Geometry::Edge(prev) if Arc::ptr_eq(prev, edge))
                {
                    self.edge_colliders.insert(handle, Arc::clone(edge));
                    binding.spec.geometry = spec.geometry;
                    if !self.queries_full_refresh {
                        if self.dirty_aabb_handles.len() >= self.collider_set.len().max(64) {
                            self.queries_full_refresh = true;
                            self.dirty_aabb_handles.clear();
                        } else {
                            self.dirty_aabb_handles.push(handle);
                        }
                    }
                    self.queries_dirty = true;
                    mass_dirty = true;
                }
            }
            for handle in contact_wake {
                self.collect_contact_wakeups(handle, &mut wake);
            }
            for handle in hooks_dirty {
                self.sync_contact_hooks(handle);
            }
            if mass_dirty && let Some(parent) = parent {
                self.mark_mass_properties_dirty(parent);
            }
            if !wake.is_empty() {
                me_base::sort::sort_unstable_by_key(&mut wake, |handle| handle.into_raw_parts());
                wake.dedup();
                for &handle in &wake {
                    self.island_manager.wake_up(&mut self.rigid_body_set, handle, true);
                }
            }
            self.scratch.collider_specs = specs;
            self.scratch.wake = wake;
            self.scratch.seen_slots = seen;
            self.scratch.stale_slots = stale;
            return;
        }

        let mut current = self.entity_to_colliders.remove(&entity).unwrap_or_default();
        let mut mass_dirty = false;
        for (slot, mut spec) in specs.drain(..) {
            spec.surface = spec.surface.with_layer_mask(layer_mask);
            seen.insert(slot);
            if let Some(binding) = current.get_mut(&slot)
                && self.collider_set[binding.handle].parent() == parent
                && binding.spec.geometry.matches(&spec.geometry)
            {
                let handle = binding.handle;
                let pose_dirty = pose_changed(binding.spec.pose, spec.pose);
                let surface_dirty = binding.spec.surface != spec.surface;
                let owner = self.collider_to_entity.get_mut(&handle).unwrap();
                let body_enabled_changed = owner.body_enabled != body_enabled;
                let sensor_changed = owner.is_sensor != spec.surface.sensor;
                owner.body_enabled = body_enabled;
                if pose_dirty || surface_dirty || body_enabled_changed {
                    let mut contact_dirty = false;
                    let collider = &mut self.collider_set[handle];
                    if surface_dirty {
                        let groups_dirty = spec.surface.groups() != collider.collision_groups();
                        contact_dirty = spec.surface.apply(collider) || groups_dirty;
                        owner.group = group;
                        if sensor_changed {
                            collider.set_sensor(spec.surface.sensor);
                            collider.set_active_collision_types(spec.surface.collision_types());
                            owner.is_sensor = spec.surface.sensor;
                            owner.sensor_generation += 1;
                            if spec.surface.sensor {
                                self.sensor_count += 1;
                            } else {
                                self.sensor_count = self.sensor_count.saturating_sub(1);
                            }
                            self.changed_sensors.insert(handle);
                        }
                        binding.spec.surface = spec.surface;
                        mass_dirty = true;
                    }
                    if body_enabled_changed || sensor_changed && parent.is_none_or(|parent| self.rigid_body_set[parent].is_fixed()) {
                        crate::colliders2d::refresh_pair_filters(collider);
                    }
                    if pose_dirty {
                        if parent.is_some() {
                            collider.set_position_wrt_parent(spec.pose);
                            mass_dirty = true;
                        } else {
                            collider.set_position(spec.pose);
                        }
                        binding.spec.pose = spec.pose;
                    }
                    if contact_dirty {
                        self.collect_contact_wakeups(handle, &mut wake);
                    }
                    if body_enabled_changed { self.sync_contact_hooks(handle); }
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry
                    && !matches!(&binding.spec.geometry, crate::colliders2d::Geometry::Edge(prev) if Arc::ptr_eq(prev, edge))
                {
                    self.edge_colliders.insert(handle, Arc::clone(edge));
                    binding.spec.geometry = spec.geometry;
                    mass_dirty = true;
                }
                continue;
            }

            let shape = spec.geometry.build(frame, computed, slot);
            if let Some(previous) = current.remove(&slot) {
                let replacing = shape.is_some() && self.collider_set[previous.handle].parent() == parent
                    && previous.spec.surface.sensor == spec.surface.sensor;
                self.remove_collider(world, previous.handle, replacing.then_some(slot), events);
                mass_dirty = true;
            }
            if let Some(shape) = shape {
                let mut collider = spec.surface.build(shape, spec.pose);
                if matches!(&spec.geometry, crate::colliders2d::Geometry::Edge(_))
                    || matches!(&spec.geometry, crate::colliders2d::Geometry::Polygon(polygon) if polygon.needs_contact_filter())
                {
                    collider.set_active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
                }
                let handle = if let Some(parent) = parent {
                    self.collider_set.insert_with_parent(collider, parent, &mut self.rigid_body_set)
                } else {
                    self.collider_set.insert(collider)
                };
                if spec.surface.sensor {
                    self.sensor_count += 1;
                }
                self.collider_to_entity.insert(handle, ColliderOwner { entity, group, is_sensor: spec.surface.sensor, slot, body_enabled, sensor_generation: 0 });
                if let crate::colliders2d::Geometry::Polygon(polygon) = &spec.geometry {
                    self.polygon_colliders.insert(handle, Arc::clone(polygon));
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry {
                    self.edge_colliders.insert(handle, Arc::clone(edge));
                }
                if !body_enabled || self.relative_joints.contact_owners.contains(&entity) { self.sync_contact_hooks(handle); }
                current.insert(slot, ColliderBinding { handle, spec });
                mass_dirty = true;
            }
        }
        if seen.len() < current.len() {
            let surviving_chunk = current.range(ColliderSlot::Chunk([i32::MIN; 2])..)
                .find(|(slot, _)| seen.contains(slot))
                .map(|(_, binding)| binding.spec.surface.sensor);
            for &slot in current.keys() {
                if !seen.contains(&slot) { stale.push(slot); }
            }
            for &slot in &stale {
                let binding = current.remove(&slot).unwrap();
                // A contour may move to another owner chunk after a split or merge.
                // Keep the old pair counted until the solver sees the new owner.
                let replacing = matches!(slot, ColliderSlot::Chunk(_)) && surviving_chunk == Some(binding.spec.surface.sensor);
                self.remove_collider(world, binding.handle, replacing.then_some(slot), events);
            }
            mass_dirty = true;
        }
        if mass_dirty && let Some(parent) = parent {
            self.mark_mass_properties_dirty(parent);
        }
        if !current.is_empty() {
            self.entity_to_colliders.insert(entity, current);
        }
        me_base::sort::sort_unstable_by_key(&mut wake, |handle| handle.into_raw_parts());
        wake.dedup();
        for &handle in &wake {
            self.island_manager.wake_up(&mut self.rigid_body_set, handle, true);
        }
        self.scratch.collider_specs = specs;
        self.scratch.wake = wake;
        self.scratch.seen_slots = seen;
        self.scratch.stale_slots = stale;
    }

    pub(super) fn collect_contact_wakeups(&self, handle: ColliderHandle, wake: &mut Vec<RigidBodyHandle>) {
        let mut collect = |collider| {
            if let Some(body) = self.collider_set.get(collider).and_then(|c| c.parent())
                && let Some(entity) = self.body_entity(body)
                && !self.body_is_frozen(entity)
                && self.rigid_body_set[body].is_dynamic()
            {
                wake.push(body);
            }
        };
        collect(handle);
        for pair in self.narrow_phase.contact_pairs_with(handle) {
            if pair.has_any_active_contact() {
                collect(if pair.collider1 == handle { pair.collider2 } else { pair.collider1 });
            }
        }
    }

    pub(super) fn sync_polygon(&mut self, entity: Entity, matrix: Mat4, collider: Option<&Collider2D>, log_issues: bool) -> Option<(Arc<PolygonGeometry>, Vec2)> {
        let Some(collider) = collider.filter(|collider| collider.enabled) else {
            self.polygon_cache.remove(&entity);
            return None;
        };
        let (multi, single_vertices, multi_paths) = match &collider.shape {
            ColliderShape2D::Polygon { vertices } => (false, Some(vertices.as_slice()), None),
            ColliderShape2D::MultiPolygon { paths } => (true, None, Some(paths.as_slice())),
            _ => {
                self.polygon_cache.remove(&entity);
                return None;
            }
        };
        let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset);
        let cache_hit = self.polygon_cache.get(&entity).is_some_and(|entry| match (single_vertices, multi_paths) {
            (Some(vertices), None) => entry.matches_single(vertices, mapping),
            (None, Some(paths)) => entry.matches(paths, mapping),
            _ => false,
        });
        if !cache_hit {
            let owned_single;
            let paths = match (single_vertices, multi_paths) {
                (Some(vertices), None) => {
                    owned_single = vec![vertices.to_vec()];
                    owned_single.as_slice()
                }
                (None, Some(paths)) => paths,
                _ => unreachable!(),
            };
            let entry = CachedPolygon::build(paths, mapping, multi);
            if let Err(issue) = entry.result {
                *self.polygon_diagnostic_counts.entry(entity).or_default() += 1;
                if log_issues {
                    match issue {
                        PolygonColliderIssue2D::InvalidShape(error) => tracing::warn!(?entity, ?error, "InvalidColliderShape2D"),
                        PolygonColliderIssue2D::DegenerateTransform => tracing::warn!(?entity, "DegenerateColliderScale"),
                    }
                }
            }
            self.polygon_cache.insert(entity, entry);
        }
        Some((Arc::clone(self.polygon_cache.get(&entity)?.result.as_ref().ok()?), mapping?.scaled_offset()))
    }
}
