export type ScriptCameraFollowBounds =
  | { min: readonly [number, number]; max: readonly [number, number] }
  | readonly [number, number, number, number];

export type ScriptVec2 = [number, number];
export type ScriptFixedRect = readonly [width: number, height: number, pivotX: number, pivotY: number];
export type ScriptVec3 = [number, number, number];
export interface ScriptAimConstraint3D {
  /** Imported bone names from the skeleton root through the joint. */
  readonly jointPath: readonly string[];
  /** Nonzero direction in the joint's local space. */
  readonly localAxis: Readonly<ScriptVec3>;
  /** Target point in the skinned model's space. */
  readonly modelTarget: Readonly<ScriptVec3>;
  /** Influence from 0 to 1. */
  readonly weight: number;
}
export type ScriptNavPathStatus2D = "found" | "unreachable" | "invalidTilemap" | "invalidStart" | "invalidGoal" | "invalidOptions" | "budgetExceeded" | "unavailable";
export interface ScriptNavQueryOptions2D {
  /** Inclusive cell bounds. Each side can contain up to 128 cells. */
  minCell: Readonly<ScriptVec2>;
  maxCell: Readonly<ScriptVec2>;
  /** Swept circle radius in world units. Defaults to zero. */
  radius?: number;
  /** Static obstacle scene-layer bits. Defaults to all layers. */
  obstacleLayerMask?: number;
  /** Whole number from 1 to 4096. Defaults to 1024. */
  maxExpansions?: number;
}
export interface ScriptNavPathResult2D {
  readonly status: ScriptNavPathStatus2D;
  readonly cells: readonly Readonly<ScriptVec2>[];
  readonly waypoints: readonly Readonly<ScriptVec2>[];
}
export type ScriptNavPathStatus3D = "Complete" | "Partial" | "Unreachable" | "InvalidStart" | "InvalidTarget" | "NavMeshUnavailable";
export type ScriptAgentState3D = "Stopped" | "Moving" | "Arrived";
export interface ScriptNavQueryOptions3D {
  queryExtents?: ScriptVec3;
  allowPartial?: boolean;
  /** Optional NavMesh agent type ID for findPath3D. Defaults to 0. */
  agentTypeId?: number;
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
export interface ScriptNavAvoidanceSettings3D {
  /** Integer 0–100. Lower values yield less. Defaults to 50. */
  priority?: number;
  /** Prediction time in seconds, 0.1–10. Defaults to 2. */
  predictionTime?: number;
  /** Limit of 1–256 nearest neighbors. Null or omitted leaves it unlimited. */
  neighborLimit?: number | null;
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
  readonly avoidance: Readonly<Required<ScriptNavAvoidanceSettings3D>>;
  readonly agentTypeId: number;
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
export type ScriptJointSpringModel = "force" | "acceleration";
export type ScriptJointMotion3D = "locked" | "limited" | "free";
export type ScriptConfigurableAxis3D = "x" | "y" | "z" | "angularX" | "angularY" | "angularZ";
export interface ScriptJointDrive3D {
  readonly stiffness: number;
  readonly damping: number;
  readonly maxForce: number;
  readonly model: ScriptJointSpringModel;
}
export interface ScriptDistanceJointSettings {
  autoConfigureDistance?: boolean;
  distance: number;
  maxDistanceOnly: boolean;
}
export interface ScriptSpringJointSettings {
  autoConfigureDistance?: boolean;
  restLength: number;
  stiffness: number;
  damping: number;
  springModel?: ScriptJointSpringModel;
}
export interface ScriptPrismaticJointLimits {
  enabled: boolean;
  minDistance: number;
  maxDistance: number;
}
export interface ScriptPrismaticJointMotor {
  enabled: boolean;
  speed: number;
  maxForce: number;
}
export interface ScriptDistanceJoint2D {
  readonly enabled: boolean;
  readonly connectedEntity: EntityId | null;
  readonly collideConnected: boolean;
  readonly autoConfigureConnectedAnchor: boolean;
  readonly localAnchorA: readonly [number, number];
  readonly localAnchorB: readonly [number, number];
  readonly autoConfigureDistance: boolean;
  readonly distance: number;
  readonly maxDistanceOnly: boolean;
  readonly currentDistance: number | null;
  readonly isActive: boolean;
}
export interface ScriptSpringJoint2D {
  readonly enabled: boolean;
  readonly connectedEntity: EntityId | null;
  readonly collideConnected: boolean;
  readonly autoConfigureConnectedAnchor: boolean;
  readonly localAnchorA: readonly [number, number];
  readonly localAnchorB: readonly [number, number];
  readonly autoConfigureDistance: boolean;
  readonly restLength: number;
  readonly stiffness: number;
  readonly damping: number;
  readonly springModel: ScriptJointSpringModel;
  readonly currentDistance: number | null;
  readonly isActive: boolean;
}
export interface ScriptPrismaticJoint2D {
  readonly enabled: boolean;
  readonly connectedEntity: EntityId | null;
  readonly collideConnected: boolean;
  readonly autoConfigureConnectedAnchor: boolean;
  readonly localAnchorA: readonly [number, number];
  readonly localAnchorB: readonly [number, number];
  readonly localAxisA: readonly [number, number];
  readonly localAxisB: readonly [number, number];
  readonly referenceAngleDeg: number;
  readonly useLimits: boolean;
  readonly minDistance: number;
  readonly maxDistance: number;
  readonly useMotor: boolean;
  readonly motorSpeed: number;
  readonly maxForce: number;
  readonly currentPosition: number | null;
  readonly currentSpeed: number | null;
  readonly isActive: boolean;
}
export interface ScriptDistanceJoint3D extends ScriptJoint3DState {
  readonly autoConfigureDistance: boolean;
  readonly distance: number;
  readonly maxDistanceOnly: boolean;
  readonly currentDistance: number | null;
}
export interface ScriptSpringJoint3D extends ScriptJoint3DState {
  readonly autoConfigureDistance: boolean;
  readonly restLength: number;
  readonly stiffness: number;
  readonly damping: number;
  readonly springModel: ScriptJointSpringModel;
  readonly currentDistance: number | null;
}
export interface ScriptPrismaticJoint3D extends ScriptJoint3DState {
  readonly localAxisA: readonly [number, number, number];
  readonly localAxisB: readonly [number, number, number];
  readonly referenceAngleDeg: number;
  readonly useLimits: boolean;
  readonly minDistance: number;
  readonly maxDistance: number;
  readonly useMotor: boolean;
  readonly motorSpeed: number;
  readonly maxForce: number;
  readonly currentPosition: number | null;
  readonly currentSpeed: number | null;
}
export interface ScriptConfigurableJoint3D extends ScriptJoint3DState {
  readonly localAxisA: readonly [number, number, number];
  readonly localSecondaryAxisA: readonly [number, number, number];
  readonly localAxisB: readonly [number, number, number];
  readonly localSecondaryAxisB: readonly [number, number, number];
  readonly xMotion: ScriptJointMotion3D;
  readonly yMotion: ScriptJointMotion3D;
  readonly zMotion: ScriptJointMotion3D;
  readonly angularXMotion: ScriptJointMotion3D;
  readonly angularYMotion: ScriptJointMotion3D;
  readonly angularZMotion: ScriptJointMotion3D;
  readonly linearLimitX: readonly [number, number];
  readonly linearLimitY: readonly [number, number];
  readonly linearLimitZ: readonly [number, number];
  readonly angularLimitXDeg: readonly [number, number];
  readonly angularLimitYDeg: readonly [number, number];
  readonly angularLimitZDeg: readonly [number, number];
  readonly targetPosition: readonly [number, number, number];
  readonly targetVelocity: readonly [number, number, number];
  readonly targetRotationDeg: readonly [number, number, number];
  readonly targetAngularVelocityDeg: readonly [number, number, number];
  readonly xDrive: ScriptJointDrive3D;
  readonly yDrive: ScriptJointDrive3D;
  readonly zDrive: ScriptJointDrive3D;
  readonly angularXDrive: ScriptJointDrive3D;
  readonly angularYDrive: ScriptJointDrive3D;
  readonly angularZDrive: ScriptJointDrive3D;
  readonly limitStiffness: number;
  readonly limitDamping: number;
  readonly breakForce: number;
  readonly breakTorque: number;
  readonly currentLinearOffset: readonly [number, number, number] | null;
  readonly currentAngularOffsetDeg: readonly [number, number, number] | null;
  readonly currentForce: number;
  readonly currentTorque: number;
  readonly isBroken: boolean;
}
export interface ScriptConfigurableJointMotion3D {
  x?: ScriptJointMotion3D;
  y?: ScriptJointMotion3D;
  z?: ScriptJointMotion3D;
  angularX?: ScriptJointMotion3D;
  angularY?: ScriptJointMotion3D;
  angularZ?: ScriptJointMotion3D;
}
export interface ScriptConfigurableJointLimits3D {
  linearX?: readonly [number, number];
  linearY?: readonly [number, number];
  linearZ?: readonly [number, number];
  angularXDeg?: readonly [number, number];
  angularYDeg?: readonly [number, number];
  angularZDeg?: readonly [number, number];
}
export interface ScriptConfigurableJointDrive3D extends ScriptJointDrive3D {
  axis: ScriptConfigurableAxis3D;
}
export interface ScriptConfigurableJointTarget3D {
  position?: readonly [number, number, number];
  velocity?: readonly [number, number, number];
  rotationDeg?: readonly [number, number, number];
  angularVelocityDeg?: readonly [number, number, number];
}
export interface ScriptConfigurableJointBreak3D {
  breakForce: number;
  breakTorque: number;
}
export interface ScriptAnimatorState3D {
  readonly currentState: string;
  readonly stateTime: number;
  readonly normalizedTime: number;
  readonly subStatePath: readonly string[];
}
export type CapsuleAxis2D = "horizontal" | "vertical";

export interface ScriptBoxCastOptions2D {
  layerMask?: number;
  includeSensors?: boolean;
  includeSolids?: boolean;
  excludeSelf?: boolean;
  excludeEntity?: EntityId | null;
}

export type ScriptRayHit2D = Readonly<{
  entity: Readonly<EntityId>;
  toi: number;
  point: Readonly<ScriptVec2>;
  normal: Readonly<ScriptVec2>;
  isSensor: boolean;
}>;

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
export type ScriptCollisionEvent2D = Readonly<{
  kind: "enter" | "exit";
  entityA: Readonly<EntityId>;
  entityB: Readonly<EntityId>;
  point: Readonly<ScriptVec2>;
  normalAToB: Readonly<ScriptVec2>;
}>;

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

export interface ScriptMixerEffects {
  /** Cutoff is in [20, 20000] Hz. */
  lowPass: { cutoffHz: number; bypass: boolean };
  /** Wet is in [0, 1] and decay is in [0.2, 5] seconds. */
  reverb: { wet: number; decaySeconds: number; bypass: boolean };
  /** Threshold is in [-80, 0] dB, ratio in [1, 20], attack in [0.1, 200] ms, release in [1, 2000] ms. */
  compressor: { thresholdDb: number; ratio: number; attackMs: number; releaseMs: number; bypass: boolean };
  /** Delay is in [1, 2000] ms, feedback in [0, 0.95] and wet in [0, 1]. */
  echo: { delayMs: number; feedback: number; wet: number; bypass: boolean };
}

export interface ScriptVoiceOcclusionOptions {
  /** Unsigned 32-bit layer mask for solid 3D colliders. Defaults to all layers. */
  layerMask?: number;
  /** Voice gain multiplier in [0, 1] while blocked. Defaults to 0.35. */
  blockedGain?: number;
  /** Low-pass cutoff in [20, 20000] Hz while blocked. Defaults to 1200. */
  cutoffHz?: number;
}

export interface ScriptVoice3DOptions {
  /** Source volume multiplier in [0, 1]. Defaults to 1. */
  volume?: number;
  loop?: boolean;
  /** Distance at full volume. Defaults to 1. */
  minDistance?: number;
  /** Distance at silence. Defaults to 40. Must exceed minDistance. */
  maxDistance?: number;
  /** Applies the Doppler shift from source and listener motion. One world unit is one meter. Defaults to false. */
  doppler?: boolean;
  /** Enables occlusion by solid 3D colliders between the voice and the active listener. Use {} for defaults. */
  occlusion?: ScriptVoiceOcclusionOptions;
}

/** QuickJS mixer API. Getters read committed state. Writes commit in call order after a successful callback. */
export interface ScriptAudioApi {
  getGroupVolume(group: string): number | null;
  isGroupMuted(group: string): boolean | null;
  /** Native only. Returns the committed parameters of an existing insert, or null. */
  getGroupEffect<K extends keyof ScriptMixerEffects>(group: string, effect: K): Readonly<ScriptMixerEffects[K]> | null;
  /** Native only. Stages a nonempty update to an existing insert. Returns false for invalid input or a missing insert. */
  setGroupEffect<K extends keyof ScriptMixerEffects>(group: string, effect: K, patch: Partial<ScriptMixerEffects[K]>): boolean;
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
  /** Native-only spatial playback of an active AudioSource at a world position. Shares VM-local slots with playVoice2D. */
  playVoice3D(target: EntityId, slot: number, position: Readonly<ScriptVec3>, options?: ScriptVoice3DOptions): boolean;
  /** Native-only controls for a slot started with playVoice2D or playVoice3D. */
  updateVoice(slot: number, volume: number, loop: boolean): boolean;
  pauseVoice(slot: number): boolean;
  resumeVoice(slot: number): boolean;
  stopVoice(slot: number): boolean;
  getVoiceState(slot: number): "playing" | "paused" | "stopped" | null;
  /** Base playback speed and pitch multiplier in [0.05, 4]. A Doppler-enabled voice also applies its motion multiplier. */
  setVoicePitch(slot: number, pitch: number): boolean;
  /** Fades a gain multiplier in [0, 1]. Omit fromGain to continue from the current fade gain. */
  fadeVoice(slot: number, gain: number, seconds: number, fromGain?: number): boolean;
  fadeInVoice(slot: number, seconds: number): boolean;
  /** Fades to silence while the voice keeps playing. */
  fadeOutVoice(slot: number, seconds: number): boolean;
  /** Seeks in clip seconds. Looping voices wrap. Seeking to the end stops a non-looping voice. */
  seekVoice(slot: number, seconds: number): boolean;
  /** Committed playback position in clip seconds, or null when the slot is inactive or invalid. */
  getVoicePosition(slot: number): number | null;
  /** Updates world position and distance range. Use resetMotion for a teleport. Passing null restores 2D playback and suspends occlusion until a new position is set. */
  setVoiceSpatial(slot: number, position: Readonly<ScriptVec3> | null, minDistance?: number, maxDistance?: number, resetMotion?: boolean): boolean;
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
export type ScriptAndroidPermissionStatus = "unsupported" | "undeclared" | "unavailable" | "granted" | "denied" | "pending";

export interface ScriptAndroidPermissions {
  getStatus(name: string): ScriptAndroidPermissionStatus;
  /** Stages an Android permission request. Query getStatus for the Android result. */
  request(name: string): boolean;
}

export interface ScriptFramePacing {
  /** The requested FPS limit, or null when uncapped or unsupported. */
  getTargetFrameRate(): number | null;
  /** Use null to remove the FPS limit or an integer from 1 to 1000. */
  setTargetFrameRate(rate: number | null): boolean;
  /** The requested VSync setting, or null when unsupported. */
  getVSync(): boolean | null;
  setVSync(enabled: boolean): boolean;
}

export interface ScriptQuality {
  /** Active quality preset index, or null when unavailable. */
  getLevel(): number | null;
  /** Total number of configured quality presets. */
  getLevelCount(): number;
  /** Preset name at the given index, or the active preset name when omitted. */
  getLevelName(index?: number): string | null;
  /** Ordered list of all configured quality preset names. */
  getLevelNames(): readonly string[];
  /** Stage a quality preset switch by index or case-insensitive name. Throws TypeError on invalid argument type. */
  setLevel(indexOrName: number | string): boolean;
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
export interface ScriptTimerOptions { readonly unscaled?: boolean; }
export interface ScriptWaitForSeconds { readonly seconds: number; }
export interface ScriptCoroutine { cancel(): boolean; }
export interface ScriptCoroutineIterator { next(ctx: ScriptContext): { done?: boolean; value?: ScriptWaitForSeconds | void }; }

export interface ScriptHostApi {
  getTimeScale(): number;
  /** Stage a finite non-negative scale for subsequent frames, where 0 pauses simulation time. */
  setTimeScale(scale: number): boolean;
  /** Schedule a slot-owned callback with a fresh context. Delays use milliseconds and simulation time by default. */
  setTimeout(handler: (ctx: ScriptContext) => void, milliseconds?: number, options?: ScriptTimerOptions): number | null;
  /** Schedule a repeating slot-owned callback. Runs at most once per frame. */
  setInterval(handler: (ctx: ScriptContext) => void, milliseconds?: number, options?: ScriptTimerOptions): number | null;
  clearTimeout(id: number): boolean;
  clearInterval(id: number): boolean;
  /** Run a synchronous generator in the slot. An empty yield waits for the next simulated Update. */
  startCoroutine(script: ScriptCoroutineIterator | ((ctx: ScriptContext) => ScriptCoroutineIterator)): ScriptCoroutine | null;
  WaitForSeconds(seconds: number, options?: ScriptTimerOptions): ScriptWaitForSeconds;
  /** Queue a project-relative .prefab.ron source in native Play. The callback must complete successfully. */
  instantiatePrefab(path: string, options?: ScriptPrefabSpawnOptions): ScriptPrefabSpawnRequest;
  /** Read a recent prefab spawn result after a lifecycle synchronization. Pending and expired requests return null. */
  getPrefabSpawnResult(requestId: number): ScriptPrefabSpawnResult | null;
  /** Queue an active entity with an identity local transform. Native Play applies it after the callback succeeds. */
  createEntity(options?: ScriptEntityCreateOptions): ScriptEntityCreateRequest;
  /** Clone the source subtree and remap its internal entity references. Omit parent to create a root in the source scene. */
  cloneEntity(source: ScriptEntityTarget, options?: ScriptEntityCloneOptions): ScriptEntityCreateRequest;
  /** Read a recent result after synchronization. Pending, rolled-back and expired requests return null. */
  getEntityCreateResult(requestId: number): ScriptEntityCreateResult | null;
  /** Queue removal of an entity and its descendants in native Play. In a component callback, an omitted target means self. */
  destroyEntity(target?: ScriptEntityTarget): ScriptEntityCommandResult;
  /** Append the target to a parent in its scene, or to the scene root with null. Preserves its local transform. */
  setEntityParent(target: ScriptEntityTarget, parent: ScriptEntityTarget | null): ScriptEntityCommandResult;
  /** Queue a default component. Components that are already attached keep their settings. */
  addComponent(target: ScriptEntityTarget, kind: ScriptRuntimeComponent): ScriptEntityCommandResult;
  /** Queue removal of a controlled component. A missing component has no effect. */
  removeComponent(target: ScriptEntityTarget, kind: ScriptRuntimeComponent): ScriptEntityCommandResult;
  /** Check whether a live or pending entity has a controlled component. Throws RangeError for an unknown component name. */
  hasComponent(kind: ScriptRuntimeComponent): boolean;
  hasComponent(target: ScriptEntityTarget | null, kind: ScriptRuntimeComponent): boolean;
  /** Find the first live scene entity with an exact, case-sensitive tag. Includes inactive entities. */
  findEntityWithTag(tag: string): EntityId | null;
  /** Find live scene entities with an exact, case-sensitive tag in deterministic order. Includes inactive entities. */
  findEntitiesWithTag(tag: string): readonly EntityId[];
  readonly physics2d: ScriptPhysics2D;
  resizeRenderTexture(rt: string | ScriptAssetRef | EntityId, width: number, height: number): void;
  getRenderTextureSize(rt?: string | ScriptAssetRef | EntityId): readonly [number, number] | null;
  readonly localization: ScriptLocalization;
  readonly androidPermissions: ScriptAndroidPermissions;
  readonly framePacing: ScriptFramePacing;
  readonly quality: ScriptQuality;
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
    /** Queue an unload of the last loaded additive scene, or select a loaded scene by path or unique name on desktop. */
    unloadAdditive(pathOrUniqueName?: string): boolean;
    current(): ActiveRuntimeScene | null;
    /** The last loaded additive scene still present. */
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
  /** Return the closest 2D ray hit. Distance uses world units. */
  raycast2D(origin: Readonly<ScriptVec2>, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D & { solid?: boolean }): ScriptRayHit2D | null;
  boxCast2D(origin: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, angleDegrees: number, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D): ScriptBoxCastHit2D | null;
  /** Full width and height, counterclockwise degrees. Returns ordered hits from the current physics snapshot. */
  overlapCapsule2D(center: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, axis: CapsuleAxis2D, angleDegrees: number, options?: ScriptCapsuleOverlapOptions2D): readonly ScriptCapsuleOverlapHit2D[];
  /** Read solid contact points from the latest completed fixed step. */
  getContacts2D(entity: EntityId, options?: ScriptContactQuery2D): readonly ScriptContactPoint2D[];
  capsuleCast2D(origin: Readonly<ScriptVec2>, size: Readonly<ScriptVec2>, axis: CapsuleAxis2D, angleDegrees: number, direction: Readonly<ScriptVec2>, maxDistance: number, options?: ScriptBoxCastOptions2D): ScriptBoxCastHit2D | null;
  /** Desktop only. Finds a face-connected route over painted Tilemap cells through static obstacles. */
  findPath2D(tilemap: EntityId, start: Readonly<ScriptVec2>, goal: Readonly<ScriptVec2>, options: ScriptNavQueryOptions2D): ScriptNavPathResult2D;
  /** Native host. Returns a reference to the entity's published Single collider. */
  colliderDistanceRef2D(entity: EntityId): ScriptColliderDistanceRef2D | null;
  /** Native host. A positive distance is separation and a negative distance is penetration. */
  colliderDistance2D(a: ScriptColliderDistanceRef2D | null, b: ScriptColliderDistanceRef2D | null): ScriptColliderDistance2D;
  /** Returns entities in published physics hierarchy order. */
  overlapPoint2D(point: Readonly<ScriptVec2>, options?: ScriptBoxCastOptions2D): ReadonlyArray<Readonly<EntityId>>;
  getColliderRef2D(entity: Readonly<EntityId>): ScriptColliderRef2D | null;
  ignoreCollision2D(a: ScriptColliderRef2D, b: ScriptColliderRef2D, ignore?: boolean): boolean;
  findPath3D(start: ScriptVec3, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): ScriptNavPathResult3D;
  getAgentStatus(target?: EntityId | null): ScriptAgentStatus3D | null;
  setDestination(target: EntityId | null, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  /** Switch an existing obstacle between footprint carving and bounds blocking at the next navigation sync. */
  setNavObstacleCarving(target: EntityId | null, carve: boolean): void;
  /** Apply runtime avoidance settings after a successful callback. Omitted fields use defaults. */
  setAgentAvoidance(target: EntityId | null, settings: ScriptNavAvoidanceSettings3D): void;
  /** Native navigation. Read the committed unsigned area mask. Bit N allows area N. Returns null when the target has no agent. */
  getAgentAreaMask(target?: EntityId | null): number | null;
  /** Native navigation. Stage a Play mask from 0 to 0xffffffff inclusive. A successful change replans an active destination at the next fixed step. */
  setAgentAreaMask(target: EntityId | null, mask: number): void;
  /** Native navigation. Read the committed cost multiplier for an integer area ID from 0 to 31. The default cost is 1. Returns null when the target has no agent. */
  getAgentAreaCost(target: EntityId | null, area: number): number | null;
  /** Native navigation. Stage a Play cost for an integer area ID from 0 to 31. The cost must remain positive and finite as a 32-bit float. A successful change replans an active destination at the next fixed step. */
  setAgentAreaCost(target: EntityId | null, area: number, cost: number): void;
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
  getBodyVelocity3D(target?: EntityId | null): ScriptVec3 | null;
  getGravity2D(): ScriptVec2 | null;
  getGravity3D(): ScriptVec3 | null;
  setGravity2D(gravity: Readonly<ScriptVec2>): void;
  setGravity3D(gravity: Readonly<ScriptVec3>): void;

  /** Apply a world-space force for the next fixed step. */
  addForce2D(target: EntityId | null, force: Readonly<ScriptVec2>): void;
  addForce2D(force: Readonly<ScriptVec2>): void;
  addForce3D(target: EntityId | null, force: Readonly<ScriptVec3>): void;
  addForce3D(force: Readonly<ScriptVec3>): void;
  addImpulse2D(target: EntityId | null, impulse: Readonly<ScriptVec2>): void;
  addImpulse2D(impulse: Readonly<ScriptVec2>): void;
  addImpulse3D(target: EntityId | null, impulse: Readonly<ScriptVec3>): void;
  addImpulse3D(impulse: Readonly<ScriptVec3>): void;
  /** Read the last published solver mass, centers of mass and inertia about the center of mass. */
  getBodyMassProperties2D(target?: EntityId | null): ScriptBodyMassProperties2D | null;
  getBodyPointVelocity2D(worldPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyPointVelocity2D(target: EntityId | null, worldPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyRelativePointVelocity2D(localPoint: readonly [number, number]): ScriptVec2 | null;
  getBodyRelativePointVelocity2D(target: EntityId | null, localPoint: readonly [number, number]): ScriptVec2 | null;
  /** Read the committed fixed joint snapshot. */
  getFixedJoint2D(target?: EntityId | null): ScriptFixedJoint2D | null;
  /** Read the committed hinge joint snapshot. */
  getHingeJoint2D(target?: EntityId | null): ScriptHingeJoint2D | null;
  /** Native only. This write commits after a successful callback. */
  setFixedJoint2DEnabled(target: EntityId | null, enabled: boolean): void;
  setFixedJoint2DEnabled(enabled: boolean): void;
  /** Native only. Connect to a live entity in the same scene, or pass null to disconnect. */
  setFixedJoint2DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setFixedJoint2DConnectedBody(body: EntityId | null): void;
  /** Native only. This write commits after a successful callback. */
  setFixedJoint2DCollideConnected(target: EntityId | null, collide: boolean): void;
  setFixedJoint2DCollideConnected(collide: boolean): void;
  /** Native only. This write commits after a successful callback. */
  setHingeJoint2DEnabled(target: EntityId | null, enabled: boolean): void;
  setHingeJoint2DEnabled(enabled: boolean): void;
  /** Native only. Connect to a live entity in the same scene, or pass null to disconnect. */
  setHingeJoint2DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setHingeJoint2DConnectedBody(body: EntityId | null): void;
  /** Native only. This write commits after a successful callback. */
  setHingeJoint2DCollideConnected(target: EntityId | null, collide: boolean): void;
  setHingeJoint2DCollideConnected(collide: boolean): void;
  /** Native only. Angles are finite 32-bit floats in degrees, with minDeg <= maxDeg. */
  setHingeJoint2DLimits(target: EntityId | null, limits: ScriptHingeJointLimits2D): void;
  setHingeJoint2DLimits(limits: ScriptHingeJointLimits2D): void;
  /** Native only. Speed in degrees per second and nonnegative torque must be finite 32-bit floats. */
  setHingeJoint2DMotor(target: EntityId | null, motor: ScriptHingeJointMotor2D): void;
  setHingeJoint2DMotor(motor: ScriptHingeJointMotor2D): void;
  getDistanceJoint2D(target?: EntityId | null): ScriptDistanceJoint2D | null;
  getSpringJoint2D(target?: EntityId | null): ScriptSpringJoint2D | null;
  getPrismaticJoint2D(target?: EntityId | null): ScriptPrismaticJoint2D | null;
  setDistanceJoint2DEnabled(target: EntityId | null, enabled: boolean): void;
  setDistanceJoint2DEnabled(enabled: boolean): void;
  setDistanceJoint2DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setDistanceJoint2DConnectedBody(body: EntityId | null): void;
  setDistanceJoint2DCollideConnected(target: EntityId | null, collide: boolean): void;
  setDistanceJoint2DCollideConnected(collide: boolean): void;
  setDistanceJoint2DSettings(target: EntityId | null, settings: ScriptDistanceJointSettings): void;
  setDistanceJoint2DSettings(settings: ScriptDistanceJointSettings): void;
  setSpringJoint2DEnabled(target: EntityId | null, enabled: boolean): void;
  setSpringJoint2DEnabled(enabled: boolean): void;
  setSpringJoint2DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setSpringJoint2DConnectedBody(body: EntityId | null): void;
  setSpringJoint2DCollideConnected(target: EntityId | null, collide: boolean): void;
  setSpringJoint2DCollideConnected(collide: boolean): void;
  setSpringJoint2DSettings(target: EntityId | null, settings: ScriptSpringJointSettings): void;
  setSpringJoint2DSettings(settings: ScriptSpringJointSettings): void;
  setPrismaticJoint2DEnabled(target: EntityId | null, enabled: boolean): void;
  setPrismaticJoint2DEnabled(enabled: boolean): void;
  setPrismaticJoint2DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setPrismaticJoint2DConnectedBody(body: EntityId | null): void;
  setPrismaticJoint2DCollideConnected(target: EntityId | null, collide: boolean): void;
  setPrismaticJoint2DCollideConnected(collide: boolean): void;
  setPrismaticJoint2DLimits(target: EntityId | null, limits: ScriptPrismaticJointLimits): void;
  setPrismaticJoint2DLimits(limits: ScriptPrismaticJointLimits): void;
  setPrismaticJoint2DMotor(target: EntityId | null, motor: ScriptPrismaticJointMotor): void;
  setPrismaticJoint2DMotor(motor: ScriptPrismaticJointMotor): void;
  getFixedJoint3D(target?: EntityId | null): ScriptFixedJoint3D | null;
  getHingeJoint3D(target?: EntityId | null): ScriptHingeJoint3D | null;
  getDistanceJoint3D(target?: EntityId | null): ScriptDistanceJoint3D | null;
  getSpringJoint3D(target?: EntityId | null): ScriptSpringJoint3D | null;
  getPrismaticJoint3D(target?: EntityId | null): ScriptPrismaticJoint3D | null;
  getConfigurableJoint3D(target?: EntityId | null): ScriptConfigurableJoint3D | null;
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
  setDistanceJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setDistanceJoint3DEnabled(enabled: boolean): void;
  setDistanceJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setDistanceJoint3DConnectedBody(body: EntityId | null): void;
  setDistanceJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setDistanceJoint3DCollideConnected(collide: boolean): void;
  setDistanceJoint3DSettings(target: EntityId | null, settings: ScriptDistanceJointSettings): void;
  setDistanceJoint3DSettings(settings: ScriptDistanceJointSettings): void;
  setSpringJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setSpringJoint3DEnabled(enabled: boolean): void;
  setSpringJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setSpringJoint3DConnectedBody(body: EntityId | null): void;
  setSpringJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setSpringJoint3DCollideConnected(collide: boolean): void;
  setSpringJoint3DSettings(target: EntityId | null, settings: ScriptSpringJointSettings): void;
  setSpringJoint3DSettings(settings: ScriptSpringJointSettings): void;
  setPrismaticJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setPrismaticJoint3DEnabled(enabled: boolean): void;
  setPrismaticJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setPrismaticJoint3DConnectedBody(body: EntityId | null): void;
  setPrismaticJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setPrismaticJoint3DCollideConnected(collide: boolean): void;
  setPrismaticJoint3DLimits(target: EntityId | null, limits: ScriptPrismaticJointLimits): void;
  setPrismaticJoint3DLimits(limits: ScriptPrismaticJointLimits): void;
  setPrismaticJoint3DMotor(target: EntityId | null, motor: ScriptPrismaticJointMotor): void;
  setPrismaticJoint3DMotor(motor: ScriptPrismaticJointMotor): void;
  setConfigurableJoint3DEnabled(target: EntityId | null, enabled: boolean): void;
  setConfigurableJoint3DEnabled(enabled: boolean): void;
  setConfigurableJoint3DConnectedBody(target: EntityId | null, body: EntityId | null): void;
  setConfigurableJoint3DConnectedBody(body: EntityId | null): void;
  setConfigurableJoint3DCollideConnected(target: EntityId | null, collide: boolean): void;
  setConfigurableJoint3DCollideConnected(collide: boolean): void;
  setConfigurableJoint3DMotion(target: EntityId | null, motion: ScriptConfigurableJointMotion3D): void;
  setConfigurableJoint3DMotion(motion: ScriptConfigurableJointMotion3D): void;
  setConfigurableJoint3DLimits(target: EntityId | null, limits: ScriptConfigurableJointLimits3D): void;
  setConfigurableJoint3DLimits(limits: ScriptConfigurableJointLimits3D): void;
  setConfigurableJoint3DDrive(target: EntityId | null, drive: ScriptConfigurableJointDrive3D): void;
  setConfigurableJoint3DDrive(drive: ScriptConfigurableJointDrive3D): void;
  setConfigurableJoint3DTarget(target: EntityId | null, targetState: ScriptConfigurableJointTarget3D): void;
  setConfigurableJoint3DTarget(targetState: ScriptConfigurableJointTarget3D): void;
  setConfigurableJoint3DBreak(target: EntityId | null, limits: ScriptConfigurableJointBreak3D): void;
  setConfigurableJoint3DBreak(limits: ScriptConfigurableJointBreak3D): void;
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
  setBodyVelocity3D(target: EntityId | null, velocity: Readonly<ScriptVec3>): void;
  setBodyVelocity3D(velocity: Readonly<ScriptVec3>): void;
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
  /** Set the temporary Aim on an assembled Skinned Mesh 3D, or clear it with null. */
  setAimConstraint3D(target: EntityId | null, constraint: ScriptAimConstraint3D | null): void;
  setAimConstraint3D(constraint: ScriptAimConstraint3D | null): void;
  /** Read the committed 3D Animator state snapshot. Omit target for the callback entity. */
  getAnimatorState3D(target?: EntityId | null): ScriptAnimatorState3D | null;
  /** Stage the 3D foot IK blend weight in [0, 1]. */
  setFootIkWeight3D(target: EntityId | null, weight: number): void;
  setFootIkWeight3D(weight: number): void;
  /** Stage a 3D rig constraint weight in [0, 1] by zero-based constraint index. */
  setRigConstraintWeight3D(target: EntityId | null, index: number, weight: number): void;
  setRigConstraintWeight3D(index: number, weight: number): void;
  setAnimationPaused(target: EntityId | null, paused: boolean): void;
  /** Restart the target's current animation driver when this callback commits. */
  replayAnimation(target?: EntityId | null): void;
  /** Reserve a ticket for replay of a native Once clip. It becomes observable on a successful callback commit. */
  replayAnimationTracked(target?: EntityId | null): string;
  /** Start playing the target's TimelineDirector when this callback commits. */
  playTimeline(target?: EntityId | null): void;
  /** Stop playing the target's TimelineDirector when this callback commits. */
  stopTimeline(target?: EntityId | null): void;
  /** Seek the target's TimelineDirector to a non-negative time in seconds. */
  setTimelineTime(target: EntityId | null, seconds: number): void;
  setTimelineTime(seconds: number): void;
  /** Sample world-space Terrain3D height at `(worldX, worldZ)`, or null if absent/out of bounds. */
  sampleTerrainHeight(target: EntityId | null, worldX: number, worldZ: number): number | null;
  /** Sample world-space Terrain3D unit normal at `(worldX, worldZ)`, or null if absent/out of bounds. */
  sampleTerrainNormal(target: EntityId | null, worldX: number, worldZ: number): { x: number; y: number; z: number } | null;
  /** Set or clear (`null`/`undefined`) a BehaviorTreeAgent3D blackboard key. Key must be <= 128 UTF-8 bytes. */
  setBlackboardValue(target: EntityId | null, key: string, value: ScriptBlackboardValue | null | undefined): boolean;
  /** Read a BehaviorTreeAgent3D blackboard key, or null if absent. */
  getBlackboardValue(target: EntityId | null, key: string): ScriptBlackboardValue | null;
  /** Read the highest-awareness AiPerception3D target, or null if none. */
  getPerceivedTarget(target?: EntityId | null): ScriptPerceivedTarget | null;
  /** Emit an AI noise stimulus at `position` with non-negative `radius` and `loudness`. */
  emitAiNoise(position: ScriptVec3 | { x: number; y: number; z: number }, radius: number, loudness: number, teamId?: number): boolean;
  /** Drain queued BehaviorTreeAgent3D script actions for `target`. */
  drainBehaviorActions(target?: EntityId | null): ScriptBehaviorAction[];
  /** Apply control inputs to a Vehicle3D entity. */
  setVehicleInput(target: EntityId | null, input: ScriptVehicleInput): boolean;
  /** Read committed telemetry for a Vehicle3D entity, or null if absent. */
  getVehicleTelemetry(target?: EntityId | null): ScriptVehicleTelemetry | null;
  /** Set wind vector and optional turbulence on a Cloth3D entity. */
  setClothWind(target: EntityId | null, wind: ScriptVec3 | { x: number; y: number; z: number }, turbulence?: number): boolean;
  /** Apply an impulse vector to a SoftBody3D entity. */
  addSoftBodyImpulse(target: EntityId | null, impulse: ScriptVec3 | { x: number; y: number; z: number }): boolean;
  /** Host a multiplayer session on the given UDP/TCP port (0..65535). */
  netHost(port: number): boolean;
  /** Connect to a multiplayer host address (e.g. "127.0.0.1:7777"). */
  netConnect(addr: string): boolean;
  /** Disconnect from the active multiplayer session. */
  netDisconnect(): boolean;
  /** Read the current multiplayer session status snapshot. */
  netGetStatus(): ScriptNetStatus;
  /** Send an RPC for a NetworkObject3D entity. Target defaults to "server". */
  netSendRpc(entity: EntityId | null, method: string, payload: string, target?: ScriptNetRpcTarget): boolean;
  /** Drain queued incoming RPCs globally or for a single entity. */
  netDrainRpcs(entity?: EntityId | null): ScriptNetRpc[];
  /** Stage a replicated property update (or clear with null/undefined) on a NetworkObject3D entity. */
  netSetProp(entity: EntityId | null, key: string, value: ScriptNetPropValue | null | undefined): boolean;
  /** Read a replicated property value on a NetworkObject3D entity (includes staged writes). */
  netGetProp(entity: EntityId | null, key: string): ScriptNetPropValue | null;
  /** Submit a predicted client input sample. */
  netSubmitInput(moveVec3: ScriptVec3 | { x: number; y: number; z: number }, lookYaw: number, buttons: number): boolean;
  /** List currently mounted DLC pak archives. */
  dlcListMounted(): ScriptDlcMountInfo[];
  /** Stage mounting a DLC pak archive with optional expected BLAKE3 hex digest and priority. */
  dlcMountPak(id: string, relPath: string, expectedBlake3?: string | null, priority?: number): boolean;
  /** Stage unmounting a DLC pak archive by ID. */
  dlcUnmount(id: string): boolean;
  /** Read UTF-8 text from a mounted DLC virtual path, or null if absent. */
  dlcReadText(virtualPath: string): string | null;
  setLightIntensity2D(target: EntityId | null, intensity: number): void;
  setLightOuterRadius2D(target: EntityId | null, radius: number): void;
  setLightShadows2D(target: EntityId | null, enabled: boolean): void;
  /** Applies to a spot Light2D. Angles in degrees: inner in [0, 360], outer in [1, 360], inner <= outer. */
  setLightSpotAngles2D(target: EntityId | null, innerAngleDeg: number, outerAngleDeg: number): void;
  /** Applies to a shadow-casting Light2D. Softness in [0, 2]. */
  setLightShadowSoftness2D(target: EntityId | null, softness: number): void;
  /** Applies to a Light2D. Light height in [0.05, 256]. */
  setLightHeight2D(target: EntityId | null, height: number): void;
  /** Queue a manual realtime reflection probe recapture when this callback commits. */
  requestReflectionProbeRender(target?: EntityId | null): void;
  /** Local Button flag. Null means the target has no Button. */
  getButtonInteractable(target: EntityId | null): boolean | null;
  setButtonInteractable(target: EntityId | null, interactable: boolean): void;
  /** Read the local MeshRenderer flag, or null when the target has no renderer. */
  getMeshRendererEnabled(target?: EntityId | null): boolean | null;
  /** Stage the local flag for the attached renderer. */
  setMeshRendererEnabled(target: EntityId | null, enabled: boolean): void;
  /** Read the local MeshRenderer base color tint in normalized RGBA, or null if unavailable. */
  getMaterialBaseColor(target?: EntityId | null): Readonly<ScriptRgba> | null;
  /** Stage the local MeshRenderer base color tint (finite values clamped to [0, 1]). */
  setMaterialBaseColor(target: EntityId | null, r: number, g: number, b: number, a: number): void;
  /** Stage the local MeshRenderer metallic factor (finite value clamped to [0, 1]). */
  setMaterialMetallic(target: EntityId | null, value: number): void;
  /** Stage the local MeshRenderer roughness factor (finite value clamped to [0, 1]). */
  setMaterialRoughness(target: EntityId | null, value: number): void;
  /** Stage the local MeshRenderer HDR emissive RGB and intensity (finite values clamped >= 0). */
  setMaterialEmissive(target: EntityId | null, r: number, g: number, b: number, intensity: number): void;
  /** Stage the local MeshRenderer alpha cutout threshold (finite value clamped to [0, 1]). */
  setMaterialAlphaCutoff(target: EntityId | null, value: number): void;
  /** Stage the local MeshRenderer UV tiling and offset. */
  setMaterialUvTransform(target: EntityId | null, tileX: number, tileY: number, offX: number, offY: number): void;
  /** Write a float property override into the entity's MaterialPropertyBlock. */
  setMaterialFloat(target: EntityId | null, nameOrId: ShaderPropertyIdInput, value: number): void;
  /** Write an HDR RGBA color property override into the entity's MaterialPropertyBlock. */
  setMaterialColor(target: EntityId | null, nameOrId: ShaderPropertyIdInput, r: number, g: number, b: number, a: number): void;
  /** Write a Vec4 property override into the entity's MaterialPropertyBlock. */
  setMaterialVec4(target: EntityId | null, nameOrId: ShaderPropertyIdInput, x: number, y: number, z: number, w: number): void;
  /** Clear all per-entity MaterialPropertyBlock overrides. */
  clearMaterialPropertyBlock(target?: EntityId | null): void;
  readonly Shader: ScriptShaderApi;
  readonly Material: ScriptMaterialApi;
  getTextColor(target?: EntityId | null): Readonly<ScriptRgba> | null;
  setTextColor(target: EntityId | null, color: ScriptRgba): void;
  getTextFontSize(target?: EntityId | null): number | null;
  setTextFontSize(target: EntityId | null, value: number): void;
  getTextRichText(target?: EntityId | null): boolean | null;
  setTextRichText(target: EntityId | null, value: boolean): void;
  getTextCharacterSpacing(target?: EntityId | null): number | null;
  setTextCharacterSpacing(target: EntityId | null, value: number): void;
  /** Frozen local Image tint before inherited opacity. Null means the target has no Image. */
  getImageColor(target: EntityId | null): Readonly<ScriptRgba> | null;
  setImageColor(target: EntityId | null, color: ScriptRgba): void;
  getImageFlipX(target?: EntityId | null): boolean | null;
  setImageFlipX(target: EntityId | null, value: boolean): void;
  getImageFlipY(target?: EntityId | null): boolean | null;
  setImageFlipY(target: EntityId | null, value: boolean): void;
  getImageCornerRadius(target?: EntityId | null): number | null;
  setImageCornerRadius(target: EntityId | null, value: number): void;
  getImageRaycastTarget(target?: EntityId | null): boolean | null;
  setImageRaycastTarget(target: EntityId | null, value: boolean): void;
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
  getRectSizeDelta(target?: EntityId | null): Readonly<ScriptVec2> | null;
  setRectSizeDelta(target: EntityId | null, value: Readonly<ScriptVec2>): void;
  getRectAnchorMin(target?: EntityId | null): Readonly<ScriptVec2> | null;
  setRectAnchorMin(target: EntityId | null, value: Readonly<ScriptVec2>): void;
  getRectAnchorMax(target?: EntityId | null): Readonly<ScriptVec2> | null;
  setRectAnchorMax(target: EntityId | null, value: Readonly<ScriptVec2>): void;
  getRectPivot(target?: EntityId | null): Readonly<ScriptVec2> | null;
  setRectPivot(target: EntityId | null, value: Readonly<ScriptVec2>): void;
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
  getSliderMinValue(target?: EntityId | null): number | null;
  getSliderMaxValue(target?: EntityId | null): number | null;
  getSliderInteractable(target?: EntityId | null): boolean | null;
  setSliderInteractable(target: EntityId | null, value: boolean): void;
  getToggleOn(target?: EntityId | null): boolean | null;
  getToggleInteractable(target?: EntityId | null): boolean | null;
  setToggleInteractable(target: EntityId | null, value: boolean): void;
  getDropdownValue(target?: EntityId | null): number | null;
  getDropdownInteractable(target?: EntityId | null): boolean | null;
  setDropdownInteractable(target: EntityId | null, value: boolean): void;
  getInputFieldText(target?: EntityId | null): string | null;
  setInputFieldText(target: EntityId | null, value: string): void;
  getInputFieldReadOnly(target?: EntityId | null): boolean | null;
  setInputFieldReadOnly(target: EntityId | null, value: boolean): void;
  getInputFieldInteractable(target?: EntityId | null): boolean | null;
  setInputFieldInteractable(target: EntityId | null, value: boolean): void;
  getProgressBarValue(target?: EntityId | null): number | null;
  setProgressBarValue(target: EntityId | null, value: number): void;
  getProgressBarNormalizedValue(target?: EntityId | null): number | null;
  getProgressBarMinValue(target?: EntityId | null): number | null;
  setProgressBarMinValue(target: EntityId | null, value: number): void;
  getProgressBarMaxValue(target?: EntityId | null): number | null;
  setProgressBarMaxValue(target: EntityId | null, value: number): void;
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
export interface ScriptContext extends ScriptHostApi {
  /** World-space lines for the Editor Scene view. Draw each frame during Play. */
  readonly gizmos: {
    line(from: ScriptVec3, to: ScriptVec3, color?: [number, number, number, number]): void;
    /** The rectangle is parallel to XY and uses min[2] as its depth. */
    rect2D(min: ScriptVec3, max: ScriptVec3, color?: [number, number, number, number]): void;
    circle2D(center: ScriptVec3, radius: number, color?: [number, number, number, number]): void;
  };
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
  setAgentAvoidance(settings: ScriptNavAvoidanceSettings3D): void;
  setAgentAvoidance(target: EntityId | null, settings: ScriptNavAvoidanceSettings3D): void;
  /** Native navigation. Stage the callback agent's unsigned Play area mask. */
  setAgentAreaMask(mask: number): void;
  setAgentAreaMask(target: EntityId | null, mask: number): void;
  /** Native navigation. Read the callback agent's committed cost for the given area ID. */
  getAgentAreaCost(area: number): number | null;
  getAgentAreaCost(target: EntityId | null, area: number): number | null;
  /** Native navigation. Stage the callback agent's Play cost for the given area ID. */
  setAgentAreaCost(area: number, cost: number): void;
  setAgentAreaCost(target: EntityId | null, area: number, cost: number): void;
  setDestination(goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  setDestination(target: EntityId | null, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
  getImageFill(target?: EntityId | null): ScriptImageFill | null;
  getImageFillAmount(target?: EntityId | null): number | null;
  getImageColor(target?: EntityId | null): Readonly<ScriptRgba> | null;
  getButtonInteractable(target?: EntityId | null): boolean | null;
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
  /** dt and elapsed use simulation seconds. unscaledDt and unscaledElapsed use frame seconds independently of the scale. */
  readonly time: Readonly<{dt: number; fixedDt: number; elapsed: number; unscaledDt: number; unscaledElapsed: number; timeScale: number; frame: number}>;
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
export type ScriptFieldOption<T extends string | number = string | number> = T | {
  label: string;
  value: T;
};
/** Optional presentation and editing rules for the desktop Inspector. */
export interface ScriptFieldInspector {
  label?: string;
  /** Slash-separated group path (up to 3 levels, e.g. "Combat/Damage"). */
  group?: string;
  tooltip?: string;
  readOnly?: boolean;
  /** Section header rendered above the field. */
  header?: string;
  /** Vertical spacing in logical pixels before the field (0–64). */
  space?: number;
}
type NumericFieldInspector = ScriptFieldInspector & {
  /** Inclusive bounds. The declared default must be within the range. */
  min?: number;
  max?: number;
  /** Render as a slider. Requires both min and max with min < max. */
  slider?: boolean;
  /** Positive step increment (integer >= 1 for i32). */
  step?: number;
  /** Optional dropdown choices (1–64 entries, unique values). */
  options?: readonly ScriptFieldOption<number>[];
};
type StringFieldInspector = ScriptFieldInspector & {
  /** Render as a multi-line text input. */
  multiline?: boolean;
  /** Optional dropdown choices (1–64 entries, unique values). */
  options?: readonly ScriptFieldOption<string>[];
};
type ValueFieldSchema =
  | {[K in keyof ScriptFieldDefaults]: {type: K; default?: ScriptFieldDefaults[K]; dataSchema?: never; componentType?: never; inspector?: K extends "i32" | "f32" ? NumericFieldInspector : K extends "string" ? StringFieldInspector : ScriptFieldInspector}}[keyof ScriptFieldDefaults]
  | {type: "asset"; default?: Partial<ScriptAssetRef> | null; dataSchema?: never; componentType?: never; inspector?: ScriptFieldInspector}
  | {type: "asset"; dataSchema: string; default?: TypedAssetFieldDefault; componentType?: never; inspector?: ScriptFieldInspector};
export type ScriptFieldSchema = ValueFieldSchema
  | {type: "entity"; componentType: ScriptNativeComponentType; default?: null; dataSchema?: never; inspector?: ScriptFieldInspector};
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
  onTriggerExit2D?(ctx: ScriptContext, sensor: EntityId, other: EntityId): void;
  onCollisionEnter2D?(ctx: ScriptContext, event: ScriptCollisionEvent2D): void;
  onCollisionExit2D?(ctx: ScriptContext, event: ScriptCollisionEvent2D): void;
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

export interface ScriptHttpRequestOptions {
  readonly url: string;
  readonly method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD";
  readonly headers?: Readonly<Record<string, string>>;
  readonly body?: string | Uint8Array;
  readonly timeoutMs?: number;
  readonly maxRedirects?: number;
}

export interface ScriptHttpResponse {
  readonly id: number;
  readonly ok: boolean;
  readonly status: number;
  readonly statusText: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: string;
  readonly error: string | null;
  readonly cancelled: boolean;
}

export interface ScriptHttpClient {
  request(options: ScriptHttpRequestOptions): number;
  poll(): readonly ScriptHttpResponse[];
  poll(requestId: number): ScriptHttpResponse | null;
  cancel(requestId: number): boolean;
  activeCount(): number;
}

export interface ScriptWebSocketOptions {
  readonly headers?: Readonly<Record<string, string>>;
  readonly timeoutMs?: number;
}

export type ScriptWebSocketState = "connecting" | "open" | "closing" | "closed";

export type ScriptWebSocketEvent =
  | { readonly socketId: number; readonly type: "open" }
  | { readonly socketId: number; readonly type: "message"; readonly isBinary: false; readonly data: string }
  | { readonly socketId: number; readonly type: "message"; readonly isBinary: true; readonly data: Uint8Array }
  | { readonly socketId: number; readonly type: "close"; readonly code: number; readonly reason: string }
  | { readonly socketId: number; readonly type: "error"; readonly error: string };

export interface ScriptWebSocketClient {
  connect(url: string, options?: ScriptWebSocketOptions): number;
  send(socketId: number, data: string | Uint8Array): boolean;
  close(socketId: number, code?: number, reason?: string): boolean;
  poll(socketId?: number): readonly ScriptWebSocketEvent[];
  state(socketId: number): ScriptWebSocketState;
  activeCount(): number;
}

export interface ScriptNetClient {
  readonly http: ScriptHttpClient;
  readonly websocket: ScriptWebSocketClient;
}

declare global {
  /** Available in desktop players built with the lan feature. */
  var MELan: ScriptLanTransport | undefined;
  /** Available in native desktop hosts for non-blocking HTTP/HTTPS and WebSocket requests. */
  var MENet: ScriptNetClient | undefined;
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

/** Exact 64-bit FNV-1a property handle returned by `Shader.propertyToId` as a decimal string. */
export type ShaderPropertyId = string;
/** Property name, precomputed decimal handle, bigint u64, or safe non-negative integer. */
export type ShaderPropertyIdInput = string | bigint | number;

export interface ScriptShaderApi {
  /** Compute the exact 64-bit FNV-1a UTF-8 property ID matching `me_asset::PropertyId::from_name`. */
  propertyToId(name: string): ShaderPropertyId;
}

export interface ScriptMaterialApi {
  getBaseColor(target?: EntityId | null): Readonly<ScriptRgba> | null;
  setBaseColor(target: EntityId | null, r: number, g: number, b: number, a: number): void;
  setMetallic(target: EntityId | null, value: number): void;
  setRoughness(target: EntityId | null, value: number): void;
  setEmissive(target: EntityId | null, r: number, g: number, b: number, intensity: number): void;
  setAlphaCutoff(target: EntityId | null, value: number): void;
  setUvTransform(target: EntityId | null, tileX: number, tileY: number, offX: number, offY: number): void;
  setFloat(target: EntityId | null, nameOrId: ShaderPropertyIdInput, value: number): void;
  setColor(target: EntityId | null, nameOrId: ShaderPropertyIdInput, r: number, g: number, b: number, a: number): void;
  setVec4(target: EntityId | null, nameOrId: ShaderPropertyIdInput, x: number, y: number, z: number, w: number): void;
  clearPropertyBlock(target?: EntityId | null): void;
}
