//! Reconcile ECS bodies, collider geometry and surface data before a step or preview.
use super::*;

impl PhysicsWorld2D {
    pub(super) fn cleanup(&mut self, world: &World, active: &HashSet<Entity>, events: &mut PhysicsEvents2D) {
        let mut removed: Vec<_> = self.orders.keys().copied().filter(|entity| !active.contains(entity)).collect();
        removed.sort_by_key(|entity| order_key(&self.orders, *entity));
        for entity in removed {
            self.ignored_collisions.revoke(entity);
            self.remove_body_and_colliders(world, entity, events);
            if world.get::<Collider2D>(entity).is_none() { self.edge_cache.remove(&entity); }
            if world.get_entity(entity).is_err() {
                self.diagnostics.retain(|(owner, _)| *owner != entity);
                self.polygon_cache.remove(&entity);
                self.polygon_diagnostic_counts.remove(&entity);
                self.edge_diagnostic_counts.remove(&entity);
            }
        }
    }

    fn remove_body_and_colliders(&mut self, world: &World, entity: Entity, events: &mut PhysicsEvents2D) {
        if let Some(bindings) = self.entity_to_colliders.remove(&entity) {
            for binding in bindings.into_values() {
                self.remove_collider(world, binding.handle, None, events);
            }
        }
        if let Some(binding) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&binding.handle);
            self.rigid_body_set.remove(binding.handle, &mut self.island_manager, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, true);
        }
    }

    pub(super) fn remove_collider(&mut self, world: &World, handle: ColliderHandle, replacement: Option<ColliderSlot>, events: &mut PhysicsEvents2D) {
        let owner = self.collider_to_entity.remove(&handle).unwrap();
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
        self.entity_to_body.insert(entity, BodyBinding { handle, config, observed_pose: frame.pose, frozen: None, display: BodyDisplayHistory::default(), point_velocity: None });
        self.body_to_entity.insert(handle, entity);
        Some(handle)
    }

    pub(super) fn sync_colliders(&mut self, world: &World, entity: Entity, frame: TransformFrame, matrix: Mat4, parent: Option<RigidBodyHandle>,
        outline: Option<(crate::colliders2d::Geometry, Vec2)>, events: &mut PhysicsEvents2D,
    ) {
        let group = 1u32 << world.get::<SceneLayer>(entity).map_or(0, |layer| layer.0.min(31));
        let particle_enabled = step::particle_body_enabled(world, entity);
        let computed = world.get::<ComputedTileColliderChunks2D>(entity);
        let collider = world.get::<Collider2D>(entity).filter(|_| !self.composites.consumes(entity));
        // Resolve once per component during normal publication. Compare the actual
        // values even when the registry was replaced by another with the same revision.
        let specs = collider_specs(frame, matrix, parent.is_some(), group, collider,
            world.get::<TilemapCollider2D>(entity).copied(), computed, outline,
            world.get_resource::<crate::PhysicsMaterial2DRegistry>());
        let mut wake = Vec::new();
        let mut previous = self.entity_to_colliders.remove(&entity).unwrap_or_default();
        let mut current = BTreeMap::new();
        for (slot, spec) in specs {
            let mut previous = previous.remove(&slot);
            if let Some(mut binding) = previous.take_if(|previous| {
                self.collider_set[previous.handle].parent() == parent && previous.spec.geometry.matches(&spec.geometry)
            }) {
                let pose_dirty = pose_changed(binding.spec.pose, spec.pose);
                let surface_dirty = binding.spec.surface != spec.surface;
                let owner = self.collider_to_entity.get_mut(&binding.handle).unwrap();
                owner.particle_enabled = particle_enabled;
                if pose_dirty || surface_dirty {
                    let mut material_dirty = false;
                    let collider = &mut self.collider_set[binding.handle];
                    if surface_dirty {
                        material_dirty = spec.surface.apply(collider);
                        owner.group = group;
                        if owner.is_sensor != spec.surface.sensor {
                            collider.set_sensor(spec.surface.sensor);
                            owner.is_sensor = spec.surface.sensor;
                            owner.sensor_generation += 1;
                            self.changed_sensors.insert(binding.handle);
                        }
                        binding.spec.surface = spec.surface;
                    }
                    if pose_dirty {
                        if parent.is_some() {
                            collider.set_position_wrt_parent(spec.pose);
                        } else {
                            collider.set_position(spec.pose);
                        }
                        binding.spec.pose = spec.pose;
                    }
                    if material_dirty {
                        self.collect_material_wakeups(binding.handle, &mut wake);
                    }
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry {
                    self.edge_colliders.insert(binding.handle, Arc::clone(edge));
                    binding.spec.geometry = spec.geometry;
                }
                current.insert(slot, binding);
                continue;
            }

            let shape = spec.geometry.build(frame, computed, slot);
            if let Some(previous) = previous {
                let replacing = shape.is_some() && self.collider_set[previous.handle].parent() == parent
                    && previous.spec.surface.sensor == spec.surface.sensor;
                self.remove_collider(world, previous.handle, replacing.then_some(slot), events);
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
                self.collider_to_entity.insert(handle, ColliderOwner { entity, group, is_sensor: spec.surface.sensor, slot, particle_enabled, sensor_generation: 0 });
                if let crate::colliders2d::Geometry::Polygon(polygon) = &spec.geometry {
                    self.polygon_colliders.insert(handle, Arc::clone(polygon));
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry {
                    self.edge_colliders.insert(handle, Arc::clone(edge));
                }
                if self.relative_joints.contact_owners.contains(&entity) { self.sync_contact_hooks(handle); }
                current.insert(slot, ColliderBinding { handle, spec });
            }
        }
        let surviving_chunk = current.range(ColliderSlot::Chunk([i32::MIN; 2])..).next().map(|(_, binding)| binding.spec.surface.sensor);
        for (slot, binding) in previous {
            // A contour may move to another owner chunk after a split or merge.
            // Keep the old pair counted until the solver sees the new owner.
            let replacing = matches!(slot, ColliderSlot::Chunk(_)) && surviving_chunk == Some(binding.spec.surface.sensor);
            self.remove_collider(world, binding.handle, replacing.then_some(slot), events);
        }
        if !current.is_empty() {
            self.entity_to_colliders.insert(entity, current);
        }
        wake.sort_unstable_by_key(|handle| handle.into_raw_parts());
        wake.dedup();
        for handle in wake {
            self.island_manager.wake_up(&mut self.rigid_body_set, handle, true);
        }
    }

    fn collect_material_wakeups(&self, handle: ColliderHandle, wake: &mut Vec<RigidBodyHandle>) {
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
        let ColliderShape2D::Polygon { vertices } = &collider.shape else {
            self.polygon_cache.remove(&entity);
            return None;
        };
        let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset);
        if !self.polygon_cache.get(&entity).is_some_and(|entry| entry.matches(vertices, mapping)) {
            let entry = CachedPolygon::build(vertices, mapping);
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
