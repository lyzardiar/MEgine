export type ScriptNativeComponentType = "CharacterController3D" | "Text" | "Image" | "Button" | "AudioSource" | "Animator" | "Camera" | "Rigidbody3D" | "Light" | "ParticleSystem3D" | "MeshRenderer" | "Canvas" | "RectTransform" | "CanvasGroup" | "Slider" | "Toggle" | "InputField" | "ProgressBar" | "Dropdown";
type ComponentInstance = Component | Transform | NativeComponent<ScriptNativeComponentType>;
export type ComponentConstructor<T extends ComponentInstance = ComponentInstance> = abstract new (...args: never[]) => T;

export declare class Transform {
  constructor(gameObject: GameObject);
  readonly gameObject: GameObject;
  local: ScriptTransform;
  position: ScriptVec3;
  rotation: ScriptRgba;
  scale: ScriptVec3;
}

declare abstract class NativeComponent<K extends ScriptNativeComponentType> {
  private readonly componentKind: K;
  readonly gameObject: GameObject;
}

export declare abstract class CharacterController3D extends NativeComponent<"CharacterController3D"> {
  /** Stage a world-space displacement in the current callback. */
  move(displacement: Readonly<ScriptVec3>): void;
  /** Read the most recently completed fixed step, or null before a result is available. */
  getMovement(): ScriptCharacterMovement3D | null;
}
/** UI component properties read the current callback snapshot. Getters throw if the component is missing. */
export declare abstract class Text extends NativeComponent<"Text"> {
  get text(): string;
  set text(value: string);
  get fontSize(): number;
  set fontSize(value: number);
  get richText(): boolean;
  set richText(value: boolean);
  /** Frozen local tint before inherited opacity. */
  get color(): Readonly<ScriptRgba>;
  set color(value: Readonly<ScriptRgba>);
  get characterSpacing(): number;
  set characterSpacing(value: number);
}
export declare abstract class Image extends NativeComponent<"Image"> {
  get fillAmount(): number;
  set fillAmount(value: number);
  /** Frozen local tint before inherited opacity. */
  get color(): Readonly<ScriptRgba>;
  set color(value: Readonly<ScriptRgba>);
  get flipX(): boolean;
  set flipX(value: boolean);
  get flipY(): boolean;
  set flipY(value: boolean);
  get cornerRadius(): number;
  set cornerRadius(value: number);
  get raycastTarget(): boolean;
  set raycastTarget(value: boolean);
}
export declare abstract class Button extends NativeComponent<"Button"> {
  /** Local flag before inherited CanvasGroup interactability. */
  get interactable(): boolean;
  set interactable(value: boolean);
}
/** Component operations use the active callback. A detached component throws ReferenceError unless a status result is documented. */
export declare abstract class AudioSource extends NativeComponent<"AudioSource"> {
  /** Stable ID of the committed explicit output group, or null if no group is bound. */
  readonly outputGroup: string | null;
  /** Queue an output group change or clear the binding with null. Returns false if the host rejects it. */
  setOutputGroup(group: string | null): boolean;
  /** Native 2D clip length in seconds, or null for unavailable, inactive or spatial sources. */
  readonly clipDuration2D: number | null;
  /** Queue an independent non-spatial voice at a volume scale of 0 to 1. */
  playOneShot2D(volumeScale?: number): boolean;
}
export declare abstract class Animator extends NativeComponent<"Animator"> {
  /** Set a declared Float parameter on the Animator runtime. */
  setFloat(name: string, value: number): void;
  /** Set a declared Int parameter to a signed 32-bit integer. */
  setInteger(name: string, value: number): void;
  setBool(name: string, value: boolean): void;
  setTrigger(name: string): void;
  resetTrigger(name: string): void;
  setOverrideWeight2D(weight: number): void;
  /** Index in the 3D Animator's authored Layers list. */
  setLayerWeight3D(layerIndex: number, weight: number): void;
  /** Index 1 or higher in the 3D AnimatorController. Its base layer has fixed weight. */
  setControllerLayerWeight(layerIndex: number, weight: number): void;
}
export declare abstract class Camera extends NativeComponent<"Camera"> {
  /** Control the attached CameraFollow2D. The host ignores requests when follow is absent. */
  setFollowTarget(target: EntityId | null, mode?: "smooth" | "snap"): void;
  snapFollow(): void;
  setFollowOffset(offset: Readonly<ScriptVec2>): void;
  setFollowBounds(bounds: ScriptCameraFollowBounds | null): void;
}
export declare abstract class Rigidbody3D extends NativeComponent<"Rigidbody3D"> {
  /** Read world-space solver velocity, or null before an active body exists. */
  get velocity(): Readonly<ScriptVec3> | null;
  set velocity(value: Readonly<ScriptVec3>);
  /** Queue a world-space force for the next fixed step. */
  addForce(force: Readonly<ScriptVec3>): void;
  addImpulse(impulse: Readonly<ScriptVec3>): void;
}
export declare abstract class Light extends NativeComponent<"Light"> {
  /** Applies to a SpotLight. Other light kinds ignore this operation. */
  setSpot(settings: { innerAngleDeg: number; outerAngleDeg: number; color: ScriptVec3 }): void;
  /** Applies to a Light2D. */
  setIntensity2D(intensity: number): void;
  /** Applies to a point or spot Light2D. */
  setOuterRadius2D(radius: number): void;
  setShadows2D(enabled: boolean): void;
  /** Applies to a spot Light2D. Angles in degrees: inner in [0, 360], outer in [1, 360], inner <= outer. */
  setSpotAngles2D(innerAngleDeg: number, outerAngleDeg: number): void;
  /** Applies to a shadow-casting Light2D. Softness in [0, 2]. */
  setShadowSoftness2D(softness: number): void;
  /** Applies to a Light2D. Light height in [0.05, 256]. */
  setHeight2D(height: number): void;
}
export declare abstract class ParticleSystem3D extends NativeComponent<"ParticleSystem3D"> {
  /** Queue a restart. An emitter that was removed reports TargetMissing. */
  play(): ParticlePlaybackResult3D;
  /** Queue a stop and clear particles on the next fixed step. */
  stop(): ParticlePlaybackResult3D;
}
export declare abstract class MeshRenderer extends NativeComponent<"MeshRenderer"> {
  /** Local rendering flag. A write takes effect after a successful callback. */
  enabled: boolean;
  /** Read the local base color tint in normalized RGBA, or null if unavailable. */
  getBaseColor(): Readonly<ScriptRgba> | null;
  setBaseColor(r: number, g: number, b: number, a: number): void;
  setMetallic(value: number): void;
  setRoughness(value: number): void;
  setEmissive(r: number, g: number, b: number, intensity: number): void;
  setAlphaCutoff(value: number): void;
  setUvTransform(tileX: number, tileY: number, offX: number, offY: number): void;
  setFloat(nameOrId: ShaderPropertyIdInput, value: number): void;
  setColor(nameOrId: ShaderPropertyIdInput, r: number, g: number, b: number, a: number): void;
  setVec4(nameOrId: ShaderPropertyIdInput, x: number, y: number, z: number, w: number): void;
  clearPropertyBlock(): void;
}
export declare abstract class Canvas extends NativeComponent<"Canvas"> {
  /** The logical Game view size, or null until layout or a fixed design size is available. */
  readonly size: Readonly<ScriptVec2> | null;
  setInputEnabled(enabled: boolean): void;
  /** The modal panel or focus target must be a descendant of this Canvas. Null clears it. */
  setModal(panel: EntityId | null): void;
  setFocus(target: EntityId | null): void;
}
export declare abstract class RectTransform extends NativeComponent<"RectTransform"> {
  get anchoredPosition(): Readonly<ScriptVec2>;
  set anchoredPosition(value: Readonly<ScriptVec2>);
  get sizeDelta(): Readonly<ScriptVec2>;
  set sizeDelta(value: Readonly<ScriptVec2>);
  get anchorMin(): Readonly<ScriptVec2>;
  set anchorMin(value: Readonly<ScriptVec2>);
  get anchorMax(): Readonly<ScriptVec2>;
  set anchorMax(value: Readonly<ScriptVec2>);
  get pivot(): Readonly<ScriptVec2>;
  set pivot(value: Readonly<ScriptVec2>);
  get rotation(): number;
  set rotation(value: number);
}
export declare abstract class CanvasGroup extends NativeComponent<"CanvasGroup"> {
  get alpha(): number;
  set alpha(value: number);
  get interactable(): boolean;
  set interactable(value: boolean);
  get blocksRaycasts(): boolean;
  set blocksRaycasts(value: boolean);
  get ignoreParentGroups(): boolean;
  set ignoreParentGroups(value: boolean);
}
export declare abstract class Slider extends NativeComponent<"Slider"> {
  get value(): number;
  set value(value: number);
  readonly minValue: number;
  readonly maxValue: number;
  get interactable(): boolean;
  set interactable(value: boolean);
}
export declare abstract class Toggle extends NativeComponent<"Toggle"> {
  get isOn(): boolean;
  set isOn(value: boolean);
  get interactable(): boolean;
  set interactable(value: boolean);
}
export declare abstract class InputField extends NativeComponent<"InputField"> {
  get text(): string;
  set text(value: string);
  get readOnly(): boolean;
  set readOnly(value: boolean);
  get interactable(): boolean;
  set interactable(value: boolean);
}
export declare abstract class ProgressBar extends NativeComponent<"ProgressBar"> {
  get value(): number;
  set value(value: number);
  readonly normalizedValue: number;
  get minValue(): number;
  set minValue(value: number);
  get maxValue(): number;
  set maxValue(value: number);
}
export declare abstract class Dropdown extends NativeComponent<"Dropdown"> {
  get value(): number;
  set value(value: number);
  get interactable(): boolean;
  set interactable(value: boolean);
}

export declare class GameObject {
  private constructor();
  readonly entity: EntityId;
  readonly transform: Transform;
  readonly ctx: ScriptContext;
  active: boolean;
  readonly name: string | null;
  readonly parent: GameObject | null;
  readonly children: GameObject[];
  resolve(entity: EntityId): GameObject;
  resolve(entity: EntityId | null | undefined): GameObject | null;
  /** MEngine compiles the zero-argument form on this.gameObject in a decorated Behaviour. */
  getComponent<T extends ComponentInstance>(): T | null;
  getComponent<T extends ComponentInstance>(type: ComponentConstructor<T>, slotId?: number): T | null;
  getComponents<T extends ComponentInstance>(type: ComponentConstructor<T>): T[];
  destroy(): ScriptEntityCommandResult;
}

export declare abstract class Component {
  /** The runtime binds the object and slot after the constructor returns. */
  readonly gameObject: GameObject;
  readonly slotId: number;
  readonly entity: EntityId;
  readonly transform: Transform;
  readonly ctx: ScriptContext;
  /** MEngine compiles the zero-argument form on this in a decorated Behaviour. */
  getComponent<T extends ComponentInstance>(): T | null;
  getComponent<T extends ComponentInstance>(type: ComponentConstructor<T>, slotId?: number): T | null;
  getComponents<T extends ComponentInstance>(type: ComponentConstructor<T>): T[];
}

export declare class Behaviour extends Component {
  /** JavaScript subclasses set this own static property to true. The TypeScript compiler sets it for @component. */
  static __mengine_component?: boolean;
  static fields?: Record<string, ScriptFieldSchema>;
  static reloadState?: BehaviourModule["reloadState"];
}

export interface Behaviour extends BehaviourHooks {}

/** Native Play pool owned by one script slot. Author the prefab root inactive to avoid a visible spawn frame. */
export declare class PrefabPool {
  constructor(source: string | ScriptAssetRef, capacity: number, options?: ScriptPrefabSpawnOptions);
  readonly capacity: number;
  readonly ready: boolean;
  readonly pending: number;
  readonly available: number;
  readonly activeCount: number;
  readonly error: string | null;
  /** Poll completed spawns and queue up to budget new ones. Ready includes objects currently on loan. */
  warm(ctx: ScriptContext, budget?: number): boolean;
  /** Activate one idle root. Return this exact handle to release it. */
  acquire(ctx: ScriptContext): EntityId | null;
  release(ctx: ScriptContext, lease: EntityId): boolean;
  /** Return all active loans. Callers reset their own gameplay state. */
  reset(ctx: ScriptContext): void;
  /** Permanently close the pool. Poll until outstanding spawns and deferred removals are drained. */
  dispose(ctx: ScriptContext): boolean;
}

type BehaviourClass<T extends Behaviour> = new () => T;
type BehaviourClassDecorator = <T extends Behaviour>(value: BehaviourClass<T>, context: ClassDecoratorContext<BehaviourClass<T>>) => void;
type BehaviourFieldDecorator<Field> = <This extends Behaviour, Value extends Field | undefined>(value: undefined, context: ClassFieldDecoratorContext<This, Value>) => void;
type SerializableField = ScriptFieldTypes[keyof ScriptFieldTypes] | NativeComponent<ScriptNativeComponentType>;

/** Mark the default TypeScript export as an MEngine component. */
export declare const component: BehaviourClassDecorator & (() => BehaviourClassDecorator);

/** Expose an instance field to the Inspector. Defaults must be literals. Lists hold up to 256 elements. A native component field accepts only null as its default. An assigned typed asset needs a GUID. */
export declare const serializeField: BehaviourFieldDecorator<SerializableField>
  & (() => BehaviourFieldDecorator<SerializableField>)
  & (<K extends keyof ScriptFieldTypes>(kind: K) => BehaviourFieldDecorator<ScriptFieldTypes[K]>)
  & ((kind: "asset", dataSchema: string) => BehaviourFieldDecorator<ScriptAssetRef | TypedAssetFieldDefault>);
