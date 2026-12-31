export type ScriptCameraFollowBounds =
  | { min: readonly [number, number]; max: readonly [number, number] }
  | readonly [number, number, number, number];

export type ScriptVec2 = [number, number];
export type ScriptFixedRect = readonly [width: number, height: number, pivotX: number, pivotY: number];
export type ScriptVec3 = [number, number, number];
export type ScriptNavPathStatus3D = "Complete" | "Partial" | "Unreachable" | "InvalidStart" | "InvalidTarget" | "NavMeshUnavailable";
export type ScriptAgentState3D = "Stopped" | "Moving" | "Arrived";
export interface ScriptNavQueryOptions3D {
  queryExtents?: ScriptVec3;
  allowPartial?: boolean;
}
export interface ScriptNavPathResult3D {
  readonly status: ScriptNavPathStatus3D;
  readonly waypoints: readonly Readonly<ScriptVec3>[];
  readonly linkSpans?: readonly ScriptNavLinkSpan3D[];
}
export interface ScriptNavLinkSpan3D {
  readonly linkId: string;
  readonly direction: "StartToEnd" | "EndToStart";
  readonly entryIndex: number;
  readonly exitIndex: number;
}
export interface ScriptAgentStatus3D {
  readonly enabled: boolean;
  readonly state: ScriptAgentState3D;
  readonly pathStatus: ScriptNavPathStatus3D | null;
  readonly hasPath: boolean;
  readonly velocity: Readonly<ScriptVec3>;
  readonly speed: number;
  readonly remainingDistance: number;
  readonly destination: Readonly<ScriptVec3> | null;
  readonly waypointCount: number;
  readonly currentWaypointIndex: number;
}
export type ScriptRgba = [number, number, number, number];
export interface ScriptTransform {
  position: ScriptVec3;
  rotation: ScriptRgba;
  scale: ScriptVec3;
}
export interface ScriptAssetRef {
  readonly guid: string | null;
  readonly path: string;
}
export type ScriptDropdownOption = string | {
  text: string;
  interactable?: boolean;
  spriteGuid?: string | null;
  spritePath?: string;
  spriteSliceId?: number;
};
export interface ScriptImageSprite {
  /** Imported Sprite asset under assets/, using forward slashes. */
  spritePath: string;
  /** Nonzero UUID from the MEngine asset sidecar. */
  spriteGuid: string;
  /** Unsigned 32-bit slice ID. Defaults to the whole image. */
  spriteSliceId?: number;
}
export type ScriptImageDrawMode = "Simple" | "Sliced" | "Tiled" | "Filled";
export type ScriptImageFillMethod = "Horizontal" | "Vertical" | "Radial90" | "Radial180" | "Radial360";
export interface ScriptImageFill {
  readonly drawMode: ScriptImageDrawMode;
  readonly method: ScriptImageFillMethod;
  readonly origin: number;
  readonly amount: number;
  readonly clockwise: boolean;
}
export interface ScriptImageFillPatch {
  drawMode?: ScriptImageDrawMode;
  method?: ScriptImageFillMethod;
  /** Integer index. Clamped to the selected method's origin range. */
  origin?: number;
  /** Finite number. Clamped to 0–1. */
  amount?: number;
  clockwise?: boolean;
}
export type ScriptMouseButton = "Left" | "Right" | "Middle" | "Back" | "Forward";
export type ScriptTouch = Readonly<{ id: number; position: ScriptVec2; phase: "down" | "move" | "up" | "cancel" }>;
export type ScriptTouchGesture =
  | Readonly<{ kind: "tap"; id: number; position: ScriptVec2 }>
  | Readonly<{ kind: "swipe"; id: number; delta: ScriptVec2 }>
  | Readonly<{ kind: "transform"; ids: readonly [number, number]; center: ScriptVec2; scale: number; rotation: number }>;
export interface ScriptInputSample {
  /** Physical game viewport pixels. Raw mouse deltas while locked. */
  readonly cursorDelta: ScriptVec2;
  /** Last absolute mouse position, or null while unavailable. */
  readonly cursorPosition: ScriptVec2 | null;
  /** Unconsumed horizontal and vertical wheel deltas. Uses host wheel units. */
  readonly wheelDelta: ScriptVec2;
  readonly mouseButtonsDown: readonly ScriptMouseButton[];
  readonly mouseButtonsPressed: readonly ScriptMouseButton[];
  readonly mouseButtonsReleased: readonly ScriptMouseButton[];
  /** Current game-owned contacts, ordered by ID. */
  readonly touches: readonly ScriptTouch[];
  /** Game-owned touch changes in arrival order, including contacts that ended this update. */
  readonly touchEvents: readonly ScriptTouch[];
  /** Tap up to 8 pixels, swipe at least 24 pixels, or two-contact transform deltas. Rotation is in radians. */
  readonly gestures: readonly ScriptTouchGesture[];
  readonly keysDown: readonly string[];
  readonly keysPressed: readonly string[];
  readonly gamepads: readonly Readonly<{
    id: number;
    buttonsDown: readonly string[];
    buttonsPressed: readonly string[];
    buttonsReleased: readonly string[];
    leftStick: ScriptVec2;
    rightStick: ScriptVec2;
    leftTrigger: number;
    rightTrigger: number;
    canVibrate: boolean;
  }>[];
}
export interface ScriptFixedJoint2D {
  readonly enabled: boolean;
  readonly connectedEntity: EntityId | null;
  readonly collideConnected: boolean;
  readonly autoConfigure: boolean;
  readonly localAnchorA: readonly [number, number];
  readonly localAnchorB: readonly [number, number];
  readonly referenceAngleDeg: number;
  readonly isActive: boolean;
}
export interface ScriptHingeJoint2D extends ScriptFixedJoint2D {
  readonly useLimits: boolean;
  readonly minAngleDeg: number;
  readonly maxAngleDeg: number;
  readonly useMotor: boolean;
  readonly motorSpeedDeg: number;
  readonly maxTorque: number;
  readonly currentAngleDeg: number | null;
  readonly currentSpeedDeg: number | null;
}
export interface ScriptHingeJointLimits2D {
  enabled: boolean;
  minDeg: number;
  maxDeg: number;
}
export interface ScriptHingeJointMotor2D {
  enabled: boolean;
  speedDeg: number;
  maxTorque: number;
}
export interface ScriptJoint3DState {
  readonly enabled: boolean;
  readonly connectedEntity: EntityId | null;
  readonly collideConnected: boolean;
  readonly autoConfigureConnectedAnchor: boolean;
  readonly localAnchorA: readonly [number, number, number];
  readonly localAnchorB: readonly [number, number, number];
  readonly isActive: boolean;
}
export interface ScriptFixedJoint3D extends ScriptJoint3DState {
  readonly referenceRotation: readonly [number, number, number, number];
}
export interface ScriptHingeJoint3D extends ScriptJoint3DState {
  readonly localAxisA: readonly [number, number, number];
  readonly localAxisB: readonly [number, number, number];
  readonly referenceAngleDeg: number;
  readonly useLimits: boolean;
  readonly minAngleDeg: number;
  readonly maxAngleDeg: number;
  readonly useMotor: boolean;
  readonly motorSpeedDeg: number;
  readonly maxTorque: number;
  readonly currentAngleDeg: number | null;
  readonly currentSpeedDeg: number | null;
}
export type ScriptHingeJointLimits3D = ScriptHingeJointLimits2D;
export type ScriptHingeJointMotor3D = ScriptHingeJointMotor2D;
export type CapsuleAxis2D = "horizontal" | "vertical";

export interface ScriptBoxCastOptions2D {
  layerMask?: number;
  includeSensors?: boolean;
  includeSolids?: boolean;
  excludeSelf?: boolean;
  excludeEntity?: EntityId | null;
}

export type ScriptBoxCastHit2D = Readonly<{
  entity: Readonly<EntityId>;
  distance: number;
  center: Readonly<ScriptVec2>;
  normal: Readonly<ScriptVec2>;
  isSensor: boolean;
}>;

declare const colliderDistanceRef2DBrand: unique symbol;
export type ScriptColliderDistanceRef2D = Readonly<{ [colliderDistanceRef2DBrand]: true }>;

export type ScriptColliderDistance2D = Readonly<{
  isValid: boolean;
  isOverlapped: boolean;
  pointA: Readonly<ScriptVec2>;
  pointB: Readonly<ScriptVec2>;
  normal: Readonly<ScriptVec2>;
  distance: number;
}>;

export type ScriptCapsuleOverlapOptions2D = ScriptBoxCastOptions2D;

export type ScriptColliderSlot2D = Readonly<{ kind: "single" } | { kind: "chunk"; x: number; y: number }>;
export type ScriptContactQuery2D = Readonly<{ selfSlot?: ScriptColliderSlot2D; otherEntity?: EntityId; layerMask?: number }>;
export type ScriptContactPoint2D = Readonly<{
  selfEntity: Readonly<EntityId>;
  selfSlot: ScriptColliderSlot2D;
  otherEntity: Readonly<EntityId>;
  otherSlot: ScriptColliderSlot2D;
  point: Readonly<ScriptVec2>;
  normal: Readonly<ScriptVec2>;
  separation: number;
}>;

export type ScriptCapsuleOverlapHit2D = Readonly<{
  entity: Readonly<EntityId>;
  slot: ScriptColliderSlot2D;
  isSensor: boolean;
}>;

export interface ScriptShapeQueryOptions3D {
  /** Unsigned 32-bit target-layer mask. Defaults to 0xffffffff. */
  layerMask?: number;
  includeSensors?: boolean;
  includeSolids?: boolean;
  /** In a component callback, exclude ctx.entity. ME uses the same current callback owner. */
  excludeSelf?: boolean;
  /** Optional explicit exclusion. With excludeSelf, this must identify the same entity. */
  excludeEntity?: EntityId | null;
}
export interface ScriptRayOptions3D extends ScriptShapeQueryOptions3D {
  /** An inside origin reports toi = 0 when true, or the exit surface when false. Defaults to true. */
  solid?: boolean;
}
export type ScriptRayHit3D = Readonly<{
  entity: EntityId;
  toi: number;
  point: Readonly<ScriptVec3>;
  normal: Readonly<ScriptVec3>;
  isSensor: boolean;
}>;
export type ScriptQueryShape3D =
  | Readonly<{ kind: "box"; halfExtents: Readonly<ScriptVec3> }>
  | Readonly<{ kind: "sphere"; radius: number }>
  | Readonly<{ kind: "capsule"; halfHeight: number; radius: number; axis?: "x" | "y" | "z" }>;
export type ScriptOverlapHit3D = Readonly<{ entity: EntityId; isSensor: boolean }>;
export type ScriptShapeCastHit3D = ScriptOverlapHit3D & Readonly<{
  distance: number;
  center: Readonly<ScriptVec3>;
  point: Readonly<ScriptVec3>;
  normal: Readonly<ScriptVec3>;
}>;
export type ScriptCharacterMovement3D = Readonly<{
  translation: Readonly<ScriptVec3>;
  grounded: boolean;
  slidingDownSlope: boolean;
}>;
/** A copied event ID can outlive its entity. Host reads return null and writes ignore an absent target. */
export type ScriptCollisionEvent3D = Readonly<{
  kind: "enter" | "exit";
  sequence: number;
  entityA: EntityId;
  entityB: EntityId;
  point: Readonly<ScriptVec3>;
  normalAToB: Readonly<ScriptVec3>;
}>;
export type ScriptTriggerEvent3D = Readonly<{
  kind: "enter" | "exit";
  sequence: number;
  sensor: EntityId;
  other: EntityId;
}>;

export type ScriptAudioCurve = "linear" | "smoothstep" | "equalpower";

/** QuickJS mixer API. Getters read committed state. Writes commit in call order after a successful callback. */
export interface ScriptAudioApi {
  getGroupVolume(group: string): number | null;
  isGroupMuted(group: string): boolean | null;
  /** Volume is in [0, 2]. The default fade is 0.005 seconds. */
  setGroupVolume(group: string, volume: number, fadeSeconds?: number): boolean;
  /** The default fade is 0.005 seconds. */
  setGroupMuted(group: string, muted: boolean, fadeSeconds?: number): boolean;
  getActiveSnapshot(): string;
  getActiveSnapshotId(): string;
  isSnapshotTransitioning(): boolean;
  /** Defaults to an immediate, linear transition. */
  transitionToSnapshot(snapshot: string, durationSeconds?: number, curve?: ScriptAudioCurve): boolean;
  /** Returns the explicitly bound stable group ID. The omitted target is the callback entity. */
  getSourceOutputGroup(target?: EntityId | null): string | null;
  /** Current clip length in seconds, or null for missing, inactive or spatial sources. */
  getClipDuration2D(target?: EntityId | null): number | null;
  /** Queue an independent 2D voice on a non-spatial AudioSource. Scale is 0..1.
   * Omit the target for this entity. True means staged, subject to callback success and voice limits. */
  playOneShot2D(target?: EntityId | null, volumeScale?: number): boolean;
  /** Independent 2D playback slots (1..4294967295) are local to this script VM.
   * Plays restart the slot. Commands commit only if the callback succeeds.
   * A true result indicates acceptance, subject to native voice limits. */
  playVoice2D(target: EntityId, slot: number, volume?: number, loop?: boolean): boolean;
  updateVoice2D(slot: number, volume: number, loop: boolean): boolean;
  pauseVoice2D(slot: number): boolean;
  resumeVoice2D(slot: number): boolean;
  stopVoice2D(slot: number): boolean;
  getVoiceState2D(slot: number): "playing" | "paused" | "stopped" | null;
  /** A null group clears the explicit route. The one-argument form targets the callback entity. */
  setSourceOutputGroup(group: string | null): boolean;
  setSourceOutputGroup(target: EntityId | null, group: string | null): boolean;
}

export interface ActiveRuntimeScene {
  readonly name: string;
  readonly path: string;
  readonly buildIndex: number | null;
  readonly enabledCount: number;
}
export interface ScriptLocalization {
  getLocale(): string;
  getSupportedLocales(): readonly string[];
  setLocale(tag: string): boolean;
  resolve(key: string, params?: Readonly<Record<string, string | number>>): string;
}
export interface ScriptUiTextLocalization {
  setLocalizationKey(target: EntityId | null, key: string): void;
  setLocalizationKey(key: string): void;
  setLocalizationParam(target: EntityId | null, name: string, value: string | number): void;
  setLocalizationParam(name: string, value: string | number): void;
  clearLocalizationParams(target?: EntityId | null): void;
}
export type ScriptActionSlot = 0 | 1;
export type ScriptRebindPolicy = "Reject" | "Swap" | "UnbindExisting";
export interface ScriptRebindState {
  readonly status: "Idle" | "Listening" | "Completed" | "Canceled" | "Conflict";
  readonly actionId?: string;
  readonly slot?: ScriptActionSlot;
  readonly candidateLabel?: string;
  readonly conflictingAction?: string;
  readonly conflictingSlot?: ScriptActionSlot;
  readonly remainingFraction?: number;
  readonly modifierLabel?: string;
  readonly unsupportedPhysicalKey?: boolean;
  readonly reason?: string;
}
export interface ScriptActionInput {
  isActionPressed(actionId: string): boolean;
  wasActionJustPressed(actionId: string): boolean;
  wasActionJustReleased(actionId: string): boolean;
  wasActionJustCanceled(actionId: string): boolean;
  isActionMapEnabled(mapName: string): boolean;
  getActionBindingLabel(actionId: string, slot: ScriptActionSlot): string | null;
  getActionBindingState(actionId: string, slot: ScriptActionSlot): Readonly<{ label: string; defaultLabel: string; custom: boolean; sharedWith?: string }> | null;
  getRebindState(): ScriptRebindState;
  hasCorruptInputOverrides(): boolean;
  setActionMapEnabled(mapName: string, enabled: boolean): void;
  startInteractiveRebind(actionId: string, slot: ScriptActionSlot, policy?: ScriptRebindPolicy): void;
  cancelInteractiveRebind(): void;
  resolveRebindConflict(policy: "Swap" | "UnbindExisting"): boolean;
  /** Examples include "Gamepad:South" and "GamepadAxis:RightX:Positive". */
  bindAction(actionId: string, slot: ScriptActionSlot, spec: string, policy?: ScriptRebindPolicy): boolean;
  resetActionBindings(actionId?: string, slot?: ScriptActionSlot): void;
  resetActionMapBindings(mapName: string): void;
  saveInputOverrides(): void;
}
export type VirtualListScrollAlign = "nearest" | "start" | "center" | "end";
export type VirtualRowValue = boolean | number | string | readonly [number, number, number, number]
  | Readonly<{ guid?: string | null; path: string; sliceId: number }>;
export type VirtualRowItem = string | Readonly<{ key: string; interactable?: boolean; fields?: Readonly<Record<string, VirtualRowValue>> }>;
export type CanvasScrollPosition = readonly [x: number, y: number];
export type VirtualRowSnapshot = Readonly<{ rowEntity: EntityId; key: string; index: number; generation: number }>;
export type VirtualRowIdentity = VirtualRowSnapshot & Readonly<{ listEntity: EntityId }>;
export type VirtualRowBind = VirtualRowSnapshot & Readonly<{ interactable: boolean; fields: Readonly<Record<string, VirtualRowValue>> }>;
export type VirtualRowControl = VirtualRowSnapshot & Readonly<{ controlEntity: EntityId; controlName: string }>;
export type VirtualRowClick = VirtualRowControl & Readonly<{ clickCount: number }>;
export type VirtualRowValueChanged = VirtualRowControl & Readonly<{ value: boolean | number | string; optionText?: string }>;

export type CanvasRaycastHit = Readonly<{ entity: EntityId; canvas: EntityId; interactable: boolean }>;
export type ScriptNodeInfo = Readonly<{
  name: string;
  parent: EntityId | null;
  /** Direct children in sibling order, including inactive nodes. */
  children: readonly EntityId[];
  /** Local active flag, independent of ancestors. */
  active: boolean;
  hasText: boolean;
  hasImage: boolean;
  /** Committed local UiImage tint in normalized RGBA, before inherited opacity. */
  imageColor: Readonly<ScriptRgba> | null;
  /** Committed local UiText tint in normalized RGBA, before inherited opacity and rich-text styling. */
  textColor: Readonly<ScriptRgba> | null;
  /** Committed tracked Once playback. A stopped, replaced or unavailable run has no matching ticket. */
  animation: Readonly<{ run: string; finished: boolean }> | null;
}>;
export type CanvasLayoutRect = readonly [minX: number, minY: number, width: number, height: number];
export type CanvasLayoutRects = Readonly<{ local: CanvasLayoutRect; parent: CanvasLayoutRect }>;
export type CanvasLayoutFlushResult = "fresh" | "unchanged" | "unavailable" | "reentrant" | "failed";
export type ParticleEmitResult2D = "NoOp" | "Unavailable" | "TargetMissing" | "UnsupportedBackend" | "Inactive" | "QueueFull" | "Queued";
export type ParticlePlaybackResult3D = "Queued" | "Unavailable" | "TargetMissing" | "Inactive";

export interface ParticleState2D {
  particleCount: number;
  isPlaying: boolean;
  isPaused: boolean;
}

declare const scriptColliderRef2DBrand: unique symbol;
export type ScriptColliderRef2D = { readonly [scriptColliderRef2DBrand]: true };

export interface ScriptBodyMassProperties2D {
  mass: number;
  localCenterOfMass: ScriptVec2;
  worldCenterOfMass: ScriptVec2;
  inertia: number;
}

export interface ScriptPhysics2D {
  /** Suppress support from one platform, or pass null for all one-way platforms. Defaults to 0.2 seconds. */
  allowOneWayPassThrough(actorEntityId: EntityId, platformEntityIdOrNull: EntityId | null, durationSec?: number): boolean;
  /** Remove all one-way pass-through requests for the actor. */
  clearOneWayPassThrough(actorEntityId: EntityId): void;
}

export interface ScriptPrefabSpawnOptions {
  readonly parent?: EntityId | null;
  /** Offset added to the root's authored local position. */
  readonly offset?: ScriptVec3;
}
export type ScriptEntityCommandResult = { readonly ok: true } | { readonly ok: false; readonly reason: string };
export type ScriptPrefabSpawnRequest = { readonly ok: true; readonly requestId: number } | Extract<ScriptEntityCommandResult, { readonly ok: false }>;
export type ScriptPrefabSpawnResult = { readonly ok: true; readonly entity: EntityId } | Extract<ScriptEntityCommandResult, { readonly ok: false }>;

export interface ScriptHostApi {
  /** Queue a project-relative .prefab.ron source in native Play. The callback must complete successfully. */
  instantiatePrefab(path: string, options?: ScriptPrefabSpawnOptions): ScriptPrefabSpawnRequest;
  /** Read a recent prefab spawn result after a lifecycle synchronization. Pending and expired requests return null. */
  getPrefabSpawnResult(requestId: number): ScriptPrefabSpawnResult | null;
  /** Queue removal of an entity and its descendants in native Play. In a component callback, an omitted target means self. */
  destroyEntity(target?: EntityId): ScriptEntityCommandResult;
  readonly physics2d: ScriptPhysics2D;
  resizeRenderTexture(rt: string | ScriptAssetRef | EntityId, width: number, height: number): void;
  getRenderTextureSize(rt?: string | ScriptAssetRef | EntityId): readonly [number, number] | null;
  readonly localization: ScriptLocalization;
  readonly uiText: ScriptUiTextLocalization;
  /** Action mapping for the QuickJS runtime. */
  readonly input: ScriptActionInput;
  readonly audio: ScriptAudioApi;
  /** Project-local data. Changes are staged until the callback succeeds. */
  readonly storage: {
    getItem(key: string): string | null;
    /** Delete with null. Up to 512 entries, 512 bytes per key and 256 KiB total UTF-8 data. */
    setItem(key: string, value: string | null): boolean;
    keys(): readonly string[];
    clear(): boolean;
    /** Named versioned save slots with checksum verification and backup fallback. */
    readonly slots: ScriptSaveSlotsApi;
  };
  /** The native OS, or "web" for the browser player. */
  getPlatform(): string;
  readonly scene: {
    /** Read a string shared by scenes during this Play or Player session. */
    getSessionValue(key: string): string | null;
    /** Stage a value for this callback, or delete with null. Allows 32 entries, 4096 UTF-8 bytes per value and 1–64 ASCII letters, digits, dots, underscores or hyphens per key. */
    setSessionValue(key: string, value: string | null): boolean;
    load(pathOrUniqueName: string): boolean;
    loadByIndex(buildIndex: number): boolean;
    loadAsync(pathOrIndex: string | number, options?: ScriptSceneLoadAsyncOptions): ScriptAsyncLoadHandle<ActiveRuntimeScene>;
    loadAdditive(pathOrUniqueName: string): boolean;
    loadAdditiveByIndex(buildIndex: number): boolean;
    unloadAdditive(): boolean;
    current(): ActiveRuntimeScene | null;
    additive(): ActiveRuntimeScene | null;
    lastError(): { readonly code: string; readonly message: string } | null;
  };
  /** Query during a callback. Direction is normalized and toi is measured in world units. By default only solid targets are included. */
  raycast3D(origin: Readonly<ScriptVec3>, direction: Readonly<ScriptVec3>, maxDistance: number, options?: ScriptRayOptions3D): ScriptRayHit3D | null;
  /** Native. Sweep at a fixed quaternion orientation [x, y, z, w]. Distance is in world units. Initial overlaps hit at zero. */
  shapeCast3D(shape: ScriptQueryShape3D, origin: Readonly<ScriptVec3>, rotation: readonly [number, number, number, number], direction: Readonly<ScriptVec3>, maxDistance: number, options?: ScriptShapeQueryOptions3D): ScriptShapeCastHit3D | null;
  /** Native. Return intersecting colliders in scene order at the supplied pose. */
  overlapShape3D(shape: ScriptQueryShape3D, origin: Readonly<ScriptVec3>, rotation: readonly [number, number, number, number], options?: ScriptShapeQueryOptions3D): readonly ScriptOverlapHit3D[];
  /** Refresh the main Game view's Canvas geometry for this callback, including staged setText writes. */
  forceUpdateCanvases(): CanvasLayoutFlushResult;
  /** Return the last published Game Canvas hits, front to back, at a physical window pixel. */
  raycastCanvasAll(screenPoint: readonly [number, number]): readonly CanvasRaycastHit[];
  getScrollRectNormalizedPosition(target: EntityId): CanvasScrollPosition | null;
  setScrollRectNormalizedPosition(target: EntityId, x: number, y: number): boolean;
  /** Read the target's pivot-local and parent-local layout rectangles in Y-up Canvas units. */
  getCanvasLayoutRect(target: EntityId): CanvasLayoutRects | null;
  /** Convert a physical Game-view point to the target pivot's Y-up layout coordinates. */
  screenPointToLocalPointInRectangle(target: EntityId, screenPoint: readonly [number, number]): readonly [number, number] | null;
  /** Test the target's layout rectangle at a physical Game-view point. */
  rectangleContainsScreenPoint(target: EntityId, screenPoint: readonly [number, number]): boolean;
  boxCast2D(origin: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, angleDegrees: number, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D): ScriptBoxCastHit2D | null;
  /** Full width and height, counterclockwise degrees. Returns ordered hits from the current physics snapshot. */
  overlapCapsule2D(center: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, axis: CapsuleAxis2D, angleDegrees: number, options?: ScriptCapsuleOverlapOptions2D): readonly ScriptCapsuleOverlapHit2D[];
  /** Read solid contact points from the latest completed fixed step. */
  getContacts2D(entity: EntityId, options?: ScriptContactQuery2D): readonly ScriptContactPoint2D[];
  capsuleCast2D(origin: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, axis: CapsuleAxis2D, angleDegrees: number, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D): ScriptBoxCastHit2D | null;
  /** Native host. Returns a reference to the entity's published Single collider. */
  colliderDistanceRef2D(entity: EntityId): ScriptColliderDistanceRef2D | null;
  /** Native host. A positive distance is separation and a negative distance is penetration. */
  colliderDistance2D(a: ScriptColliderDistanceRef2D | null, b: ScriptColliderDistanceRef2D | null): ScriptColliderDistance2D;
  /** Native runtime. Returns entities in published physics hierarchy order. */
  overlapPoint2D(point: Readonly<ScriptVec2>, options?: ScriptBoxCastOptions2D): ReadonlyArray<Readonly<EntityId>>;
  getColliderRef2D(entity: Readonly<EntityId>): ScriptColliderRef2D | null;
  ignoreCollision2D(a: ScriptColliderRef2D, b: ScriptColliderRef2D, ignore?: boolean): boolean;
  findPath3D(start: ScriptVec3, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): ScriptNavPathResult3D;
  getAgentStatus(target?: EntityId | null): ScriptAgentStatus3D | null;
  setDestination(target: EntityId | null, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  /** Switch an existing obstacle between footprint carving and bounds blocking at the next navigation sync. */
  setNavObstacleCarving(target: EntityId | null, carve: boolean): void;
  stopAgent(target?: EntityId | null): void;
  getCollisionMask3D(target?: EntityId | null): number | null;
  /** Stage an unsigned integer 0..0xffffffff. Published on callback success, and used by physics at the next sync. */
  setSpotLight(target: EntityId | null, light: { innerAngleDeg: number; outerAngleDeg: number; color: [number, number, number] }): void;
  setCollisionMask3D(target: EntityId | null, mask: number): void;
  /** Check attachment even when the controller is disabled or has no completed movement. */
  hasCharacterController3D(target?: EntityId | null): boolean;
  /** Check whether the target currently has a native component attached. */
  hasNativeComponent(target: EntityId | null, kind: ScriptNativeComponentType): boolean;
  /** Native. Stage world-space displacement for an enabled kinematic character. Requests add up before the next fixed step. */
  moveCharacter3D(target: EntityId | null, displacement: Readonly<ScriptVec3>): void;
  enableRagdoll(target?: EntityId | null): void;
  disableRagdoll(target: EntityId | null, blendDuration?: number): void;
  applyRagdollImpulse(target: EntityId | null, bone: string | number, impulse: Readonly<ScriptVec3>, worldPoint?: Readonly<ScriptVec3>): void;
  /** Native. Read the translation and grounding from the last fixed step. Omit the target for the callback owner. */
  getCharacterMovement3D(target?: EntityId | null): ScriptCharacterMovement3D | null;
  getInput(): ScriptInputSample;
  /** Request relative mouse input and a hidden cursor for this frame in a focused desktop Player. Call from onUpdate. */
  setPointerLock(enabled: boolean): void;
  /** Queue dual-motor vibration. Each strength is 0–1 and durationMs is 0–5000. Returns false for unavailable controllers. */
  setGamepadVibration(id: number, low: number, high: number, durationMs: number): boolean;
  getBodyVelocity2D(target?: EntityId | null): ScriptVec2 | null;
  /** Read the last published solver mass, centers of mass and inertia about the center of mass. */
  getBodyMassProperties2D(target?: EntityId | null): ScriptBodyMassProperties2D | null;
  getBodyPointVelocity2D(worldPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyPointVelocity2D(target: EntityId | null, worldPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyRelativePointVelocity2D(localPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyRelativePointVelocity2D(target: EntityId | null, localPoint: readonly [number, number]): ScriptVec2 | null;
  getFixedJoint2D(target?: EntityId | null): ScriptFixedJoint2D | null;
  getHingeJoint2D(target?: EntityId | null): ScriptHingeJoint2D | null;
  getFixedJoint3D(target?: EntityId | null): ScriptFixedJoint3D | null;
  getHingeJoint3D(target?: EntityId | null): ScriptHingeJoint3D | null;
  setFixedJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setFixedJoint3DEnabled(enabled: boolean): void;
  setFixedJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setFixedJoint3DConnectedBody(body: EntityId | null): void;
  setFixedJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setFixedJoint3DCollideConnected(collide: boolean): void;
  setHingeJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setHingeJoint3DEnabled(enabled: boolean): void;
  setHingeJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setHingeJoint3DConnectedBody(body: EntityId | null): void;
  setHingeJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setHingeJoint3DCollideConnected(collide: boolean): void;
  setHingeJoint3DLimits(target: EntityId | null, limits: ScriptHingeJointLimits3D): void;
  setHingeJoint3DLimits(limits: ScriptHingeJointLimits3D): void;
  setHingeJoint3DMotor(target: EntityId | null, motor: ScriptHingeJointMotor3D): void;
  setHingeJoint3DMotor(motor: ScriptHingeJointMotor3D): void;
  setFixedJointEnabled(target: EntityId | null, enabled: boolean): void;
  setFixedJointEnabled(enabled: boolean): void;
  setFixedJointConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setFixedJointConnectedBody(body: EntityId | null): void;
  setHingeJointEnabled(target: EntityId | null, enabled: boolean): void;
  setHingeJointEnabled(enabled: boolean): void;
  setHingeJointLimits(target: EntityId | null, limits: ScriptHingeJointLimits2D): void;
  setHingeJointLimits(limits: ScriptHingeJointLimits2D): void;
  setHingeJointMotor(target: EntityId | null, motor: ScriptHingeJointMotor2D): void;
  setHingeJointMotor(motor: ScriptHingeJointMotor2D): void;
  /** Logical dimensions of a Canvas root in the Game view, including roots with input disabled.
   * Before layout, a fixed Canvas may report its positive design size. Returns null for ordinary nodes. */
  getCanvasSize(target?: EntityId | null): ScriptVec2 | null;
  /** Whether the dynamic body had a valid supporting contact in the last completed fixed step. */
  isGrounded2D(target?: EntityId | null): boolean;
  setBodyVelocity2D(target: EntityId | null, velocity: ScriptVec2): void;
  setBodyVelocity2D(velocity: ScriptVec2): void;
  setBodyFrozen2D(target: EntityId | null, frozen: boolean): void;
  setBodyFrozen2D(frozen: boolean): void;
  setAnimatorFloat(target: EntityId | null, name: string, value: number): void;
  /** Set an existing Int parameter. The value must be a signed 32-bit integer. */
  setAnimatorInt(target: EntityId | null, name: string, value: number): void;
  setAnimatorBool(target: EntityId | null, name: string, value: boolean): void;
  /** Arm an existing Trigger parameter until a transition consumes it. */
  fireAnimatorTrigger(target: EntityId | null, name: string): void;
  /** Disarm an existing Trigger parameter before a transition consumes it. */
  resetAnimatorTrigger(target: EntityId | null, name: string): void;
  /** Set the 2D Animator override weight for the next animation step. Finite values are clamped to [0, 1]. */
  setAnimatorOverrideWeight(target: EntityId | null, weight: number): void;
  /** Set the live 3D Animator layer weight from the next fixed step. The index is zero-based in the authored Layers list. Finite weights are clamped to [0, 1]. Missing or unbound layers are ignored. */
  setAnimatorLayerWeight3D(target: EntityId | null, layerIndex: number, weight: number): void;
  /** Set the live 3D AnimatorController layer weight from the next fixed step. Layer 0 is the fixed base layer; indices 1..N target `layers_3d`. Finite weights are clamped to [0, 1]. */
  setLayerWeight(target: EntityId | null, layerIndex: number, weight: number): void;
  setAnimationPaused(target: EntityId | null, paused: boolean): void;
  /** Restart the target's current animation driver when this callback commits. */
  replayAnimation(target?: EntityId | null): void;
  /** Reserve a ticket for replay of a native Once clip. It becomes observable on a successful callback commit. */
  replayAnimationTracked(target?: EntityId | null): string;
  setLightIntensity2D(target: EntityId | null, intensity: number): void;
  setLightOuterRadius2D(target: EntityId | null, radius: number): void;
  setLightShadows2D(target: EntityId | null, enabled: boolean): void;
  setButtonInteractable(target: EntityId | null, interactable: boolean): void;
  setTextColor(target: EntityId | null, color: ScriptRgba): void;
  setImageColor(target: EntityId | null, color: ScriptRgba): void;
  /** Native only. Null clears the Sprite reference and leaves tint and RenderTexture intact. */
  setImageSprite(target: EntityId | null, sprite: ScriptImageSprite | null): void;
  /** Set fixed grid columns. Use 0 to restore flexible layout. */
  setGridColumns(target: EntityId | null, columns: number): void;
  setGridSpacing(target: EntityId | null, spacing: ScriptVec2): void;
  setCanvasInputEnabled(canvas: EntityId, enabled: boolean): void;
  setCanvasModal(canvas: EntityId, panel: EntityId | null): void;
  setCanvasFocus(canvas: EntityId, target: EntityId | null): void;
  consumeCanvasInput(): void;
  findEntityByName(name: string): EntityId | null;
  /** Committed node snapshot. Omit the target to read the current component owner. */
  getNodeInfo(target?: EntityId | null): ScriptNodeInfo | null;
  /** RectTransform anchor offset in Canvas units. Null when there is no RectTransform. */
  getAnchoredPosition(target?: EntityId | null): Readonly<ScriptVec2> | null;
  setAnchoredPosition(target: EntityId | null, position: Readonly<ScriptVec2>): void;
  setAnchoredPosition(position: Readonly<ScriptVec2>): void;
  /** Committed size and pivot of a fixed-anchor RectTransform, or null if unsupported. */
  getFixedRect(target?: EntityId | null): ScriptFixedRect | null;
  /** Commit dimensions in [0, 1000000] and normalized pivot coordinates together on callback success. */
  setFixedRect(target: EntityId | null, rect: ScriptFixedRect): void;
  setFixedRect(rect: ScriptFixedRect): void;
  /** Committed local Canvas RectTransform rotation in degrees, or null without a RectTransform. */
  getRectRotation(target?: EntityId | null): number | null;
  setRectRotation(target: EntityId | null, degrees: number): void;
  setRectRotation(degrees: number): void;
  getTransform(target?: EntityId | null): ScriptTransform | null;
  getText(target?: EntityId | null): string | null;
  getSpriteOrder(target?: EntityId | null): number | null;
  getSpriteColor(target?: EntityId | null): ScriptRgba | null;
  getSliderValue(target?: EntityId | null): number | null;
  getToggleOn(target?: EntityId | null): boolean | null;
  getDropdownValue(target?: EntityId | null): number | null;
  setCameraFollowTarget(camera: EntityId, target: EntityId | null, mode?: "smooth" | "snap"): void;
  snapCameraFollow(camera: EntityId): void;
  setCameraFollowOffset(camera: EntityId, offset: readonly [number, number]): void;
  setCameraFollowBounds(camera: EntityId, bounds: ScriptCameraFollowBounds | null): void;
  getImageFill(target: EntityId | null): ScriptImageFill | null;
  getImageFillAmount(target: EntityId | null): number | null;
  setImageFill(target: EntityId | null, patch: ScriptImageFillPatch): void;
  setImageFillAmount(target: EntityId | null, amount: number): void;
  getDragSource(target: EntityId | null): DragSourceState | null;
  setDragSourceInteractable(target: EntityId | null, value: boolean): void;
  setDragChannel(target: EntityId | null, channel: string): void;
  setDragPayload(target: EntityId | null, tag: string, quantity: number): void;
  getDropZone(target: EntityId | null): DropZoneState | null;
  setDropZoneInteractable(target: EntityId | null, value: boolean): void;
  setDropZoneChannels(target: EntityId | null, channels: readonly string[]): void;
  getCanvasGroupAlpha(target: EntityId | null): number | null;
  setCanvasGroupAlpha(target: EntityId | null, value: number): void;
  getCanvasGroupInteractable(target: EntityId | null): boolean | null;
  setCanvasGroupInteractable(target: EntityId | null, value: boolean): void;
  getCanvasGroupBlocksRaycasts(target: EntityId | null): boolean | null;
  setCanvasGroupBlocksRaycasts(target: EntityId | null, value: boolean): void;
  getCanvasGroupIgnoreParentGroups(target: EntityId | null): boolean | null;
  setCanvasGroupIgnoreParentGroups(target: EntityId | null, value: boolean): void;
  /** Omitted targets use the current callback entity. A null target returns null. */
  getSortingGroupEnabled(target?: EntityId | null): boolean | null;
  setSortingGroupEnabled(target: EntityId | null, value: boolean): void;
  getSortingGroupLayer(target?: EntityId | null): string | null;
  setSortingGroupLayer(target: EntityId | null, value: string): void;
  getSortingGroupOrder(target?: EntityId | null): number | null;
  setSortingGroupOrder(target: EntityId | null, value: number): void;
  getSortingGroupSortAtRoot(target?: EntityId | null): boolean | null;
  setSortingGroupSortAtRoot(target: EntityId | null, value: boolean): void;
  isActive(target?: EntityId | null): boolean;
  setPosition(target: EntityId | null, value: ScriptVec3): void;
  setPosition(value: ScriptVec3): void;
  setTransform(target: EntityId | null, value: ScriptTransform): void;
  setTransform(value: ScriptTransform): void;
  setText(target: EntityId | null, value: string): void;
  setText(value: string): void;
  setSpriteOrder(target: EntityId | null, value: number): void;
  setSpriteOrder(value: number): void;
  setSpriteColor(target: EntityId | null, value: ScriptRgba): void;
  setSpriteColor(value: ScriptRgba): void;
  setActive(target: EntityId | null, value: boolean): void;
  setActive(value: boolean): void;
  setSliderValue(target: EntityId | null, value: number, notify?: boolean): void;
  setToggleOn(target: EntityId | null, isOn: boolean, notify?: boolean): void;
  setDropdownValue(target: EntityId | null, index: number, notify?: boolean): void;
  setDropdownOptions(target: EntityId | null, options: readonly ScriptDropdownOption[]): void;
  setVirtualListItems(list: EntityId, items: readonly VirtualRowItem[]): void;
  insertVirtualListItem(list: EntityId, index: number, item: VirtualRowItem): void;
  updateVirtualListItem(list: EntityId, item: VirtualRowItem): void;
  removeVirtualListItem(list: EntityId, key: string): void;
  moveVirtualListItem(list: EntityId, key: string, toIndex: number): void;
  clearVirtualListItems(list: EntityId): void;
  scrollVirtualListToOffset(list: EntityId, offsetY: number): void;
  scrollVirtualListToIndex(list: EntityId, index: number, align?: VirtualListScrollAlign): void;
  scrollVirtualListToKey(list: EntityId, key: string, align?: VirtualListScrollAlign): void;
  getVirtualListCount(list?: EntityId | null): number | null;
  getVirtualRowIdentity(target?: EntityId | null): VirtualRowIdentity | null;
  findRowChild(rowEntity: EntityId, childName: string): EntityId | null;
  readonly log: Readonly<{
    info(message: string): void;
    warn(message: string): void;
    error(message: string): void;
  }>;
}
export type AnimationEventParam = number | boolean | string | undefined;
export interface AnimationEventContext {
  readonly clipName: string;
  readonly stateName: string | null;
  readonly tick: number;
  readonly slot: number;
  readonly playerEntityId: EntityId;
}
export type AnimationEventHandler = (param: AnimationEventParam, eventCtx: AnimationEventContext, ctx: ScriptContext) => void;
export interface ScriptGlobalHostApi extends ScriptHostApi {
  /** Queue a count on an explicit target for the next eligible fixed step. */
  emitParticles2D(target: EntityId, count: number): ParticleEmitResult2D;
  /** Read a copy of the latest CPU particle state in the current Play session. */
  getParticleState2D(target: EntityId): ParticleState2D | null;
  /** Start or restart the target's 3D emitter on the next fixed step. */
  playParticles3D(target: EntityId): ParticlePlaybackResult3D;
  /** Stop emission and clear live 3D particles on the next fixed step. */
  stopParticles3D(target: EntityId): ParticlePlaybackResult3D;
}

/** Bounded JSON data copied across script domains. The UTF-8 encoding can use up to 4096 bytes, 128 values and depth 8. */
export type ScriptMessageData = null | boolean | number | string | readonly ScriptMessageData[] | { readonly [key: string]: ScriptMessageData };

export interface ScriptEvent {
  readonly source: EntityId;
  readonly sourceSlotId: number;
  readonly name: string;
  readonly data: ScriptMessageData;
}

export interface ScriptTimerEvent {
  readonly id: number;
  readonly data: ScriptMessageData;
}

export type ScriptAssetJson = null | boolean | number | string | ScriptAssetJson[] | { [key: string]: ScriptAssetJson };

export interface ScriptAssetError {
  readonly code: "unavailable" | "invalidPath" | "unregistered" | "invalidType" | "missing" | "invalidFile" | "tooLarge" | "invalidUtf8" | "invalidJson" | "readFailed";
  readonly message: string;
}

// Keep the declaration usable with libraries that predate Symbol.asyncIterator.
type ScriptAsyncIteratorKey = typeof globalThis extends { Symbol: { asyncIterator: infer K } } ? K & symbol : never;
type ScriptAssetHandlerResult = void | null | boolean | number | string | bigint | symbol |
  (object & { readonly then?: undefined } & { readonly [K in ScriptAsyncIteratorKey]?: undefined });

/** Handlers run synchronously during Update. Their return values are ignored. */
export interface ScriptAssetHandlers<T> {
  onSuccess?(value: T, ctx: ScriptContext): ScriptAssetHandlerResult;
  onError?(error: ScriptAssetError, ctx: ScriptContext): ScriptAssetHandlerResult;
  onComplete?(ctx: ScriptContext): ScriptAssetHandlerResult;
}

export interface ScriptAssetRequest {
  /** Cancel during a successful callback on the same script instance. Canceled requests run no handlers. */
  cancel(): boolean;
}

export interface ScriptAssetReader {
  /** Read registered UTF-8 JSON up to 1 MiB. Pass a registered GUID or an assets/Data/ path. */
  readJson(reference: string, handlers?: ScriptAssetHandlers<ScriptAssetJson>): ScriptAssetRequest;
  /** Read registered UTF-8 text up to 1 MiB. Pass a registered GUID or an assets/Data/ path. */
  readText(reference: string, handlers?: ScriptAssetHandlers<string>): ScriptAssetRequest;
  /** Preload registered data or project assets asynchronously with progress 0->1. */
  preload(references: readonly string[], options?: ScriptPreloadOptions): ScriptAsyncLoadHandle<ScriptPreloadResult>;
}

export interface ScriptContext extends ScriptHostApi {
  /** Schedule reads after this callback commits. Completion handlers run synchronously in a later Update with a fresh context. */
  readonly assets: ScriptAssetReader;
  /** Stage an event for a registered slot in this Play session. A successful callback publishes it for the next Update. Both slots must still be enabled at delivery. Names use 1–64 ASCII letters, digits, dots, underscores or hyphens. */
  sendEvent(target: EntityId, slotId: number, name: string, data?: ScriptMessageData): boolean;
  /** Stage a timer owned by this slot. Delay is 0–3600 simulated seconds and must be positive for a repeating timer. It fires before onUpdate, at most once per Update. Disabled or removed slots lose their timers. */
  setTimer(delaySeconds: number, repeat?: boolean, data?: ScriptMessageData): number | null;
  /** Stage cancellation of a timer owned by this slot. */
  cancelTimer(id: number): boolean;
  /** Start or restart the callback entity's 3D emitter, or supply a target. */
  playParticles3D(target?: EntityId): ParticlePlaybackResult3D;
  /** Stop emission and clear live 3D particles on the next fixed step. */
  stopParticles3D(target?: EntityId): ParticlePlaybackResult3D;
  /** Read the committed zero-based position in the Canvas target's direct sibling group. */
  getSiblingIndex(target: EntityId | null): number | null;
  /** Queue a move for a Canvas descendant. The index must be a safe integer and is clamped on commit. */
  setSiblingIndex(target: EntityId | null, index: number): boolean;
  setNavObstacleCarving(carve: boolean): void;
  setNavObstacleCarving(target: EntityId | null, carve: boolean): void;
  setDestination(goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  setDestination(target: EntityId | null, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  getImageFill(target?: EntityId | null): ScriptImageFill | null;
  getImageFillAmount(target?: EntityId | null): number | null;
  setCameraFollowTarget(target: EntityId | null, mode?: "smooth" | "snap"): void;
  setCameraFollowTarget(camera: EntityId, target: EntityId | null, mode?: "smooth" | "snap"): void;
  snapCameraFollow(camera?: EntityId): void;
  setCameraFollowOffset(offset: readonly [number, number]): void;
  setCameraFollowOffset(camera: EntityId, offset: readonly [number, number]): void;
  setCameraFollowBounds(bounds: ScriptCameraFollowBounds | null): void;
  setCameraFollowBounds(camera: EntityId, bounds: ScriptCameraFollowBounds | null): void;
  /** Native only. Omit the target for the current entity. */
  setImageSprite(sprite: ScriptImageSprite | null): void;
  setImageSprite(target: EntityId | null, sprite: ScriptImageSprite | null): void;
  setImageFill(patch: ScriptImageFillPatch): void;
  setImageFill(target: EntityId | null, patch: ScriptImageFillPatch): void;
  setImageFillAmount(amount: number): void;
  setImageFillAmount(target: EntityId | null, amount: number): void;
  setSpotLight(light: { innerAngleDeg: number; outerAngleDeg: number; color: [number, number, number] }): void;
  setCollisionMask3D(mask: number): void;
  moveCharacter3D(displacement: Readonly<ScriptVec3>): void;
  moveCharacter3D(target: EntityId | null, displacement: Readonly<ScriptVec3>): void;
  enableRagdoll(target?: EntityId | null): void;
  disableRagdoll(blendDuration?: number): void;
  disableRagdoll(target: EntityId | null, blendDuration?: number): void;
  applyRagdollImpulse(bone: string | number, impulse: Readonly<ScriptVec3>, worldPoint?: Readonly<ScriptVec3>): void;
  applyRagdollImpulse(target: EntityId | null, bone: string | number, impulse: Readonly<ScriptVec3>, worldPoint?: Readonly<ScriptVec3>): void;
  setSpotLight(target: EntityId | null, light: { innerAngleDeg: number; outerAngleDeg: number; color: [number, number, number] }): void;
  setCollisionMask3D(target: EntityId | null, mask: number): void;
  getDragSource(target?: EntityId | null): DragSourceState | null;
  setDragSourceInteractable(value: boolean): void;
  setDragSourceInteractable(target: EntityId | null, value: boolean): void;
  setDragChannel(channel: string): void;
  setDragChannel(target: EntityId | null, channel: string): void;
  setDragPayload(tag: string, quantity: number): void;
  setDragPayload(target: EntityId | null, tag: string, quantity: number): void;
  getDropZone(target?: EntityId | null): DropZoneState | null;
  setDropZoneInteractable(value: boolean): void;
  setDropZoneInteractable(target: EntityId | null, value: boolean): void;
  setDropZoneChannels(channels: readonly string[]): void;
  setDropZoneChannels(target: EntityId | null, channels: readonly string[]): void;
  getCanvasGroupAlpha(target?: EntityId | null): number | null;
  setCanvasGroupAlpha(value: number): void;
  setCanvasGroupAlpha(target: EntityId | null, value: number): void;
  getCanvasGroupInteractable(target?: EntityId | null): boolean | null;
  setCanvasGroupInteractable(value: boolean): void;
  setCanvasGroupInteractable(target: EntityId | null, value: boolean): void;
  getCanvasGroupBlocksRaycasts(target?: EntityId | null): boolean | null;
  setCanvasGroupBlocksRaycasts(value: boolean): void;
  setCanvasGroupBlocksRaycasts(target: EntityId | null, value: boolean): void;
  getCanvasGroupIgnoreParentGroups(target?: EntityId | null): boolean | null;
  setCanvasGroupIgnoreParentGroups(value: boolean): void;
  setCanvasGroupIgnoreParentGroups(target: EntityId | null, value: boolean): void;
  setSortingGroupEnabled(value: boolean): void;
  setSortingGroupEnabled(target: EntityId | null, value: boolean): void;
  setSortingGroupLayer(value: string): void;
  setSortingGroupLayer(target: EntityId | null, value: string): void;
  setSortingGroupOrder(value: number): void;
  setSortingGroupOrder(target: EntityId | null, value: number): void;
  setSortingGroupSortAtRoot(value: boolean): void;
  setSortingGroupSortAtRoot(target: EntityId | null, value: boolean): void;
  readonly entity: EntityId;
  readonly slotId: number;
  readonly time: Readonly<{dt: number; fixedDt: number; elapsed: number; frame: number}>;
}
interface ScalarScriptFieldTypes {
  bool: boolean;
  i32: number;
  f32: number;
  vec2: ScriptVec2;
  vec3: ScriptVec3;
  color: ScriptRgba;
  string: string;
  entity: EntityId | null;
  asset: ScriptAssetRef | null;
}
type ScriptListFieldTypes = {[K in keyof ScalarScriptFieldTypes as `${K}[]`]: readonly ScalarScriptFieldTypes[K][]};
export interface ScriptFieldTypes extends ScalarScriptFieldTypes, ScriptListFieldTypes {}
type ScriptFieldDefaults = Omit<ScriptFieldTypes, "entity" | "asset" | "entity[]" | "asset[]"> & {
  entity: number | null;
  "entity[]": readonly (number | null)[];
  "asset[]": readonly (Partial<ScriptAssetRef> | null)[];
};
type TypedAssetFieldDefault = {guid: string; path?: string} | {guid?: null; path?: ""} | null;
type ValueFieldSchema =
  | {[K in keyof ScriptFieldDefaults]: {type: K; default?: ScriptFieldDefaults[K]; dataSchema?: never; componentType?: never}}[keyof ScriptFieldDefaults]
  | {type: "asset"; default?: Partial<ScriptAssetRef> | null; dataSchema?: never; componentType?: never}
  | {type: "asset"; dataSchema: string; default?: TypedAssetFieldDefault; componentType?: never};
export type ScriptFieldSchema = ValueFieldSchema
  | {type: "entity"; componentType: ScriptNativeComponentType; default?: null; dataSchema?: never};
interface BehaviourHooks {
  onAwake?(ctx: ScriptContext): void;
  onEnable?(ctx: ScriptContext): void;
  onStart?(ctx: ScriptContext): void;
  onFixedUpdate?(ctx: ScriptContext, fixedDt: number): void;
  onUpdate?(ctx: ScriptContext, dt: number): void;
  onEvent?(ctx: ScriptContext, event: ScriptEvent): void;
  onTimer?(ctx: ScriptContext, timer: ScriptTimerEvent): void;
  onCanvasClick?(ctx: ScriptContext, count: number): void;
  onCanvasLinkClick?(ctx: ScriptContext, linkId: string, spanIndex: number, count: number): void;
  onTriggerEnter2D?(ctx: ScriptContext, sensor: EntityId, other: EntityId): void;
  /** 3D hooks run after each fixed physics substep, in runtime pair order. Both live endpoints receive the same frame-local sequence number. */
  onCollisionEnter3D?(ctx: ScriptContext, event: ScriptCollisionEvent3D): void;
  onCollisionExit3D?(ctx: ScriptContext, event: ScriptCollisionEvent3D): void;
  onTriggerEnter3D?(ctx: ScriptContext, event: ScriptTriggerEvent3D): void;
  onTriggerExit3D?(ctx: ScriptContext, event: ScriptTriggerEvent3D): void;
  onBeginDrag?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDrag?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onEndDrag?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDragCancel?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDropEnter?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDropOver?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDropExit?(ctx: ScriptContext, ev: CanvasDragEvent): void;
  onDrop?(ctx: ScriptContext, ev: CanvasDragEvent): boolean | void;
  onCanvasDragAction?(ctx: ScriptContext, fnName: string, ev: CanvasDragEvent): boolean | void;
  onCanvasAction?(ctx: ScriptContext, action: string, source: EntityId, count: number): void;
  onCanvasInput?(ctx: ScriptContext, input: ScriptInputSample, mode: "editor" | "player", focused: EntityId | null): void;
  onSliderChanged?(ctx: ScriptContext, value: number): void;
  onToggleChanged?(ctx: ScriptContext, isOn: boolean): void;
  onDropdownChanged?(ctx: ScriptContext, index: number, optionText: string): void;
  onVirtualListRowBind?(ctx: ScriptContext, row: VirtualRowBind): void;
  onVirtualListRowRecycle?(ctx: ScriptContext, rowEntity: EntityId, lastKey: string, generation: number): void;
  onVirtualListRowClick?(ctx: ScriptContext, event: VirtualRowClick): void;
  onVirtualListRowValueChanged?(ctx: ScriptContext, event: VirtualRowValueChanged): void;
  onDisable?(ctx: ScriptContext): void;
  onDestroy?(ctx: ScriptContext): void;
}

export type BehaviourModule<F extends Record<string, ValueFieldSchema> = Record<string, ValueFieldSchema>> = BehaviourHooks & {
  fields?: F;
  /** Own runtime data properties eligible for migration during Editor Play reload. */
  reloadState?: Record<string, "boolean" | "number" | "string">;
} & ThisType<{[K in keyof F]: ScriptFieldTypes[F[K]["type"]]} & Record<string, unknown>>;

export type ScriptLanEvent = [kind: "open" | "data" | "close" | "error", peerId: number, data: string];

/** Optional desktop QuickJS TCP transport for private or loopback IPv4 addresses. */
export interface ScriptLanTransport {
  /** Listen on port 1024–65535 with 1–16 remote peers. Returns an error message or an empty string. */
  host(port: number, maxPeers: number): string;
  /** Start a connection to a private or loopback IPv4 literal. Poll for its result. Returns an error message or an empty string. */
  join(ip: string, port: number): string;
  /** Process network I/O. Parse the result as a JSON array of ScriptLanEvent tuples. */
  poll(): string;
  /** Queue up to 4096 UTF-8 bytes. Host peer IDs start at 1. Clients use 0. Returns an error message or an empty string. */
  send(peerId: number, data: string): string;
  /** Close the local transport or cancel a pending connection. */
  close(): void;
  /** Return the selected private IPv4 address, with 127.0.0.1 as fallback. */
  address(): string;
}

declare global {
  /** Available in desktop players built with the lan feature. */
  var MELan: ScriptLanTransport | undefined;
  const ME: ScriptGlobalHostApi;
  const Localization: ScriptLocalization;
  const me: ScriptGlobalHostApi;
}

export type CanvasDragPhase = "BeginDrag" | "Drag" | "EndDrag" | "DragCancel" | "DropEnter" | "DropOver" | "DropExit" | "Drop";
export type CanvasDragOutcome = "Pending" | "Committed" | "RejectedNoTarget" | "RejectedDisabledTarget" | "RejectedChannelMismatch" | "RejectedSelfDrop" | "RejectedByScript" | "Cancelled";
export type CanvasDragCancelReason = "ReceiverInvalid" | "CanvasInvalid" | "Escape" | "RightClick" | "FocusLost" | "Host" | "ViewChanged" | "ViewUnavailable";

export interface CanvasDragEvent {
  readonly pointerId: number;
  readonly phase: CanvasDragPhase;
  readonly sourceEntity: EntityId;
  readonly dropZoneEntity: EntityId | null;
  readonly channel: string;
  readonly payloadTag: string;
  readonly payloadQuantity: number;
  readonly windowPos: readonly [number, number];
  readonly sourceLocalPos: readonly [number, number];
  readonly dropLocalPos: readonly [number, number] | null;
  readonly dropCount: number;
  readonly outcome: CanvasDragOutcome;
  readonly cancelReason: CanvasDragCancelReason | null;
}

export interface DragSourceState {
  readonly enabled: boolean;
  readonly interactable: boolean;
  readonly channel: string;
  readonly payloadTag: string;
  readonly payloadQuantity: number;
}

export interface DropZoneState {
  readonly enabled: boolean;
  readonly interactable: boolean;
  readonly acceptedChannels: readonly string[];
  readonly allowSelfDrop: boolean;
  readonly dropCount: number;
}
