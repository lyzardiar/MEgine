# 3D physics in component scripts

The Editor and Player use the same scene host. The methods are available on `ctx` and `ME` within a synchronous callback.

## Rust host interface

| `ScriptHostAdapter` entry | Scene host behavior |
| --- | --- |
| `prepare_physics_3d(world)` | Register colliders and refresh the query index before initial callbacks. |
| `raycast_3d(world, ScriptRayQuery3D)` | Translate the request into `QueryFilter3D` and return an optional `ScriptRayHit3D`. |
| `get_collision_mask_3d(world, entity)` | Read the attached collider's unsigned mask. |
| `apply_runtime_command(world, entity, CollisionMask3D(mask))` | Commit a changed mask to the collider. Equal values leave its change tick intact. |
| `physics_events_3d(world, cursor)` | Consume the unread suffix of `PhysicsEvents3D::ordered` after each fixed step. |

## Raycasts

The shared scene host prepares 3D collider registrations and refreshes the query index before initial `onAwake` callbacks. This F0 registration does not advance physics.

`raycast3D(origin, direction, maxDistance, options?)` returns `null` or a read-only hit with `entity`, `toi`, `point`, `normal`, and `isSensor`. The origin and direction are finite three-element vectors. The direction is normalized, so `toi` and the nonnegative `maxDistance` use world units.

| Option | Default | Meaning |
| --- | --- | --- |
| `layerMask` | `0xffffffff` | Target entity layer bits. The target collider's collision mask does not affect ray filtering. |
| `includeSensors` | `false` | Include trigger colliders. |
| `includeSolids` | `true` | Include ordinary colliders. |
| `solid` | `true` | A ray beginning inside a shape reports `toi = 0`. Set to `false` to find its exit surface. |
| `excludeSelf` | `false` | Exclude the current callback's owning entity. A global batch callback has no owner. |
| `excludeEntity` | None | Exclude an explicit entity ID. This must match the owner when both exclusion options select an entity. |

Example query for the high layer fixture:

```js
const hit = ctx.raycast3D([6, 1, 5], [0, 0, -1], 10, {
    layerMask: 0x80000000,
    includeSensors: true,
    excludeSelf: true,
});
```

## Collision masks

Use `ctx.getCollisionMask3D()` for the owner and `ctx.getCollisionMask3D(entity)` or `ME.getCollisionMask3D(entity)` for another entity. An absent collider returns `null`.

`ctx.setCollisionMask3D(mask)`, `ctx.setCollisionMask3D(entity, mask)`, and `ME.setCollisionMask3D(entity, mask)` stage an unsigned integer from `0` through `0xffffffff`. Use `0x80000000` or `(1 << 31) >>> 0` for Layer 31. Reads in the same callback return the preceding committed value. On success, the next callback reads the new value and physics uses it at the next synchronization. An exception or invalid host write discards that callback's staged changes.

At the track C mutation point, clear the platform mask from a callback before the next physics substep.

```js
const gate = ctx.findEntityByName("Gate_Platform");
if (gate) ctx.setCollisionMask3D(gate, 0);
```

## Events

| Optional hook | Payload after `ctx` |
| --- | --- |
| `onCollisionEnter3D`, `onCollisionExit3D` | `{ kind, sequence, entityA, entityB, point, normalAToB }` |
| `onTriggerEnter3D`, `onTriggerExit3D` | `{ kind, sequence, sensor, other }` |

The host reads newly appended events from the ordered physics stream and dispatches them immediately after each fixed physics substep, before the next fixed script update. Both live participants receive the same frame-local sequence number, which starts at zero. Endpoint fields follow the runtime's canonical pair order. Collision normal points from `entityA` to `entityB`. Collision exits use zero point and normal. When the runtime changes the pair from solid to trigger or back within a substep, the retiring event is delivered before the new enter for that pair.

A removed counterpart can still appear as a read-only ID in an Exit event. Its getters return `null` or inactive state, and writes cannot affect it or an entity that reuses its index. Stop discards the script session and its cursor. Starting Play advances the cursor past events already in the frame buffer.
