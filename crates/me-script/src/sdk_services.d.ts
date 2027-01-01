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
declare const pendingScriptEntity: unique symbol;
export interface ScriptPendingEntity { readonly [pendingScriptEntity]: true; }
export type ScriptEntityTarget = EntityId | ScriptPendingEntity;
export interface ScriptEntityCloneOptions { readonly name?: string; readonly parent?: ScriptEntityTarget | null; }
export interface ScriptEntityCreateOptions extends ScriptEntityCloneOptions { readonly tag?: string; }
export type ScriptEntityCreateRequest = { readonly ok: true; readonly requestId: number; readonly pending: ScriptPendingEntity } | Extract<ScriptEntityCommandResult, { readonly ok: false }>;
export type ScriptEntityCreateResult = ScriptPrefabSpawnResult;
export type ScriptRuntimeComponent =
  | "SpriteRenderer" | "AudioSource" | "NavAgent3D" | "Rigidbody2D" | "Rigidbody3D"
  | "Collider2D" | "Collider3D" | "MeshRenderer" | "DirectionalLight" | "PointLight"
  | "SpotLight" | "Light2D" | "Camera3D" | "PostProcessVolume3D"
  | "RectTransform" | "UiImage" | "UiText" | "UiButton" | "Terrain3D" | "BakedLightmap3D"
  | "BehaviorTreeAgent3D" | "AiPerception3D" | "AiStimulusSource3D" | "Vehicle3D"
  | "Cloth3D" | "SoftBody3D" | "NetworkObject3D" | "NetworkTransform3D";

export type ScriptBlackboardValue = boolean | number | string | { x: number; y: number; z: number };
export interface ScriptPerceivedTarget {
  target: EntityId | null;
  lastKnownPos: { x: number; y: number; z: number };
  awareness: number;
  visible: boolean;
  heard: boolean;
}
export interface ScriptBehaviorAction {
  name: string;
  payload: string;
}
export interface ScriptVehicleInput {
  throttle?: number;
  brake?: number;
  steer?: number;
  handbrake?: boolean;
}
export interface ScriptVehicleTelemetry {
  speedMps: number;
  groundedWheels: number;
  wheelCount: number;
}
export type ScriptNetRpcTarget = "server" | "all" | "owner";
export type ScriptNetPropValue = boolean | number | string | { x: number; y: number; z: number };
export interface ScriptNetStatus {
  role: string;
  connected: boolean;
  peerId: number;
  rttMs: number;
  serverTick: number;
  peerCount: number;
}
export interface ScriptNetRpc {
  netId: number;
  senderPeer: number;
  method: string;
  payload: string;
}
export interface ScriptDlcMountInfo {
  id: string;
  priority: number;
  entryCount: number;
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
