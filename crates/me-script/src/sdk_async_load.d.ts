export type ScriptAsyncLoadStatus = "pending" | "loading" | "complete" | "failed" | "canceled";

export interface ScriptAsyncLoadError {
  readonly code: string;
  readonly message: string;
  readonly failed?: number;
  readonly total?: number;
  /** One entry per requested reference, in request order. */
  readonly items?: readonly ScriptPreloadItemResult[];
}

export interface ScriptAsyncLoadProgress {
  readonly progress: number;
  readonly phase: string;
  readonly completed: number;
  readonly total: number;
  readonly failed: number;
  readonly current: string | null;
}

export interface ScriptPreloadItemResult {
  readonly reference: string;
  readonly ok: boolean;
  readonly path: string | null;
  readonly bytes: number;
  readonly fromCache: boolean;
  readonly error: { readonly code: string; readonly message: string } | null;
}

export interface ScriptPreloadResult {
  readonly ok: boolean;
  readonly progress: number;
  readonly total: number;
  readonly loaded: number;
  readonly failed: number;
  /** One entry per requested reference, in request order. */
  readonly items: readonly ScriptPreloadItemResult[];
}

export interface ScriptAsyncLoadHandle<T> {
  readonly id: number;
  readonly progress: number;
  readonly status: ScriptAsyncLoadStatus;
  /** Lazily created Promise that resolves on completion or rejects on error/cancel. */
  readonly promise: Promise<T>;
  cancel(): boolean;
  /** Allow a staged async scene load started with activateOnReady: false to commit. */
  activate(): boolean;
}

export interface ScriptPreloadOptions {
  onProgress?(progress: number, info: ScriptAsyncLoadProgress, ctx: ScriptContext | ScriptGlobalHostApi): void;
  onComplete?(result: ScriptPreloadResult, ctx: ScriptContext | ScriptGlobalHostApi): void;
  onError?(error: ScriptAsyncLoadError, ctx: ScriptContext | ScriptGlobalHostApi): void;
}

export interface ScriptSceneLoadAsyncOptions {
  readonly additive?: boolean;
  /** Automatically commit the scene after preflight completes. Defaults to true. */
  readonly activateOnReady?: boolean;
  onProgress?(progress: number, info: ScriptAsyncLoadProgress, ctx: ScriptContext | ScriptGlobalHostApi): void;
  onComplete?(scene: ActiveRuntimeScene, ctx: ScriptContext | ScriptGlobalHostApi): void;
  onError?(error: ScriptAsyncLoadError, ctx: ScriptContext | ScriptGlobalHostApi): void;
}
