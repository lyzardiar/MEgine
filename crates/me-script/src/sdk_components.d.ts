export type ScriptNativeComponentType = "CharacterController3D" | "Text" | "Image" | "Button" | "AudioSource" | "Animator" | "Camera" | "Rigidbody3D" | "Light" | "ParticleSystem3D" | "MeshRenderer" | "Canvas";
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
export declare abstract class Text extends NativeComponent<"Text"> {
  set text(value: string);
}
export declare abstract class Image extends NativeComponent<"Image"> {
  set fillAmount(value: number);
  set color(value: ScriptRgba);
}
export declare abstract class Button extends NativeComponent<"Button"> {
  set interactable(value: boolean);
}
export declare abstract class AudioSource extends NativeComponent<"AudioSource"> {}
export declare abstract class Animator extends NativeComponent<"Animator"> {}
export declare abstract class Camera extends NativeComponent<"Camera"> {}
export declare abstract class Rigidbody3D extends NativeComponent<"Rigidbody3D"> {}
export declare abstract class Light extends NativeComponent<"Light"> {}
export declare abstract class ParticleSystem3D extends NativeComponent<"ParticleSystem3D"> {}
export declare abstract class MeshRenderer extends NativeComponent<"MeshRenderer"> {}
export declare abstract class Canvas extends NativeComponent<"Canvas"> {}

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
