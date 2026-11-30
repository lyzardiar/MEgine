export type ScriptVec2 = [number, number];
export type ScriptVec3 = [number, number, number];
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
export interface ScriptHostApi {
  findEntityByName(name: string): EntityId | null;
  getTransform(target?: EntityId | null): ScriptTransform | null;
  getText(target?: EntityId | null): string | null;
  getSpriteOrder(target?: EntityId | null): number | null;
  getSliderValue(target?: EntityId | null): number | null;
  getToggleOn(target?: EntityId | null): boolean | null;
  getDropdownValue(target?: EntityId | null): number | null;
  getCanvasGroupAlpha(target: EntityId | null): number | null;
  setCanvasGroupAlpha(target: EntityId | null, value: number): void;
  getCanvasGroupInteractable(target: EntityId | null): boolean | null;
  setCanvasGroupInteractable(target: EntityId | null, value: boolean): void;
  getCanvasGroupBlocksRaycasts(target: EntityId | null): boolean | null;
  setCanvasGroupBlocksRaycasts(target: EntityId | null, value: boolean): void;
  getCanvasGroupIgnoreParentGroups(target: EntityId | null): boolean | null;
  setCanvasGroupIgnoreParentGroups(target: EntityId | null, value: boolean): void;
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
  readonly log: Readonly<{
    info(message: string): void;
    warn(message: string): void;
    error(message: string): void;
  }>;
}
export interface ScriptContext extends ScriptHostApi {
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
  readonly entity: EntityId;
  readonly slotId: number;
  readonly time: Readonly<{dt: number; fixedDt: number; elapsed: number; frame: number}>;
}
export interface ScriptFieldTypes {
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
type ScriptFieldDefaults = Omit<ScriptFieldTypes, "entity" | "asset"> & {
  entity: number | null;
  asset: Partial<ScriptAssetRef> | null;
};
export type ScriptFieldSchema = {
  [K in keyof ScriptFieldTypes]: {type: K; default?: ScriptFieldDefaults[K]}
}[keyof ScriptFieldTypes];
export type BehaviourModule<F extends Record<string, ScriptFieldSchema> = Record<string, ScriptFieldSchema>> = {
  fields?: F;
  onAwake?(ctx: ScriptContext): void;
  onEnable?(ctx: ScriptContext): void;
  onStart?(ctx: ScriptContext): void;
  onFixedUpdate?(ctx: ScriptContext, fixedDt: number): void;
  onUpdate?(ctx: ScriptContext, dt: number): void;
  onCanvasClick?(ctx: ScriptContext, count: number): void;
  onSliderChanged?(ctx: ScriptContext, value: number): void;
  onToggleChanged?(ctx: ScriptContext, isOn: boolean): void;
  onDropdownChanged?(ctx: ScriptContext, index: number, optionText: string): void;
  onDisable?(ctx: ScriptContext): void;
  onDestroy?(ctx: ScriptContext): void;
} & ThisType<{[K in keyof F]: ScriptFieldTypes[F[K]["type"]]} & Record<string, unknown>>;
declare global {
  const ME: ScriptHostApi;
}
