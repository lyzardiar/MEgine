export type ScriptSaveSlotJson = null | boolean | number | string | readonly ScriptSaveSlotJson[] | { readonly [key: string]: ScriptSaveSlotJson };

export type ScriptSaveSlotErrorCode =
  | "unavailable"
  | "tearingDown"
  | "invalidSlot"
  | "invalidData"
  | "tooLarge"
  | "slotLimit"
  | "notFound"
  | "corrupted"
  | "versionTooNew"
  | "migrationFailed"
  | "quotaExceeded"
  | "locked"
  | "ioError";

export interface ScriptSaveSlotError {
  readonly code: ScriptSaveSlotErrorCode;
  readonly message: string;
}

export interface ScriptSaveSlotMetadata {
  readonly slot: string;
  /** Unix epoch timestamp in milliseconds recorded by the host when saved. */
  readonly updatedAt: number;
  readonly schemaVersion: number;
  readonly appVersion: string | null;
  /** UTF-8 byte length of the serialized JSON payload. */
  readonly sizeBytes: number;
  readonly hasThumbnail: boolean;
  readonly thumbnailBytes: number;
  /** Populated only when includeThumbnail is true and a thumbnail was saved. */
  readonly thumbnail: Uint8Array | null;
  /** BLAKE3 hex digest covering envelope metadata, thumbnail bytes, and JSON payload. */
  readonly checksum: string;
  /** True when the primary copy was missing or corrupt and the previous valid copy was loaded. */
  readonly recoveredFromBackup: boolean;
}

export interface ScriptSaveSlotSaveOptions {
  /** Non-negative 32-bit integer schema version. Defaults to 1. */
  readonly schemaVersion?: number;
  /** Optional game/application version string (up to 64 UTF-8 bytes). */
  readonly appVersion?: string | null;
  /** Optional thumbnail bytes (up to 256 KiB). Omitted/null keeps thumbnail off. */
  readonly thumbnail?: Uint8Array | ArrayBuffer | null;
}

export interface ScriptSaveSlotListOptions {
  /** Include decoded thumbnail bytes in returned metadata. Defaults to false. */
  readonly includeThumbnail?: boolean;
}

/** Synchronous migration callback run when stored schemaVersion < targetVersion. */
export type ScriptSaveSlotMigrationHook = (
  data: ScriptSaveSlotJson,
  fromVersion: number,
  toVersion: number,
  meta: ScriptSaveSlotMetadata,
) => ScriptSaveSlotJson;

export interface ScriptSaveSlotLoadOptions {
  /** Include decoded thumbnail bytes in returned metadata. Defaults to false. */
  readonly includeThumbnail?: boolean;
  /** Expected schema version. Older slots run migrate; newer slots fail with versionTooNew. */
  readonly targetVersion?: number;
  readonly migrate?: ScriptSaveSlotMigrationHook;
}

export type ScriptSaveSlotSaveResult =
  | { readonly ok: true; readonly meta: ScriptSaveSlotMetadata }
  | { readonly ok: false; readonly error: ScriptSaveSlotError };

export type ScriptSaveSlotLoadResult =
  | {
      readonly ok: true;
      readonly data: ScriptSaveSlotJson;
      readonly meta: ScriptSaveSlotMetadata;
      readonly migrated: boolean;
      readonly fromVersion: number;
      readonly recoveredFromBackup: boolean;
    }
  | { readonly ok: false; readonly error: ScriptSaveSlotError };

export type ScriptSaveSlotDeleteResult =
  | { readonly ok: true; readonly deleted: boolean }
  | { readonly ok: false; readonly error: ScriptSaveSlotError };

export interface ScriptSaveSlotsApi {
  /** List readable save slots sorted by updatedAt descending, then slot name ascending. */
  list(options?: ScriptSaveSlotListOptions): readonly ScriptSaveSlotMetadata[];
  /** Save JSON-compatible data atomically with checksum verification and previous-copy backup. */
  save(slot: string, data: ScriptSaveSlotJson, options?: ScriptSaveSlotSaveOptions): ScriptSaveSlotSaveResult;
  /** Load a slot with checksum verification, backup fallback, and optional schema migration. */
  load(slot: string, options?: ScriptSaveSlotLoadOptions): ScriptSaveSlotLoadResult;
  /** Delete a named slot and its backup copy. */
  delete(slot: string): ScriptSaveSlotDeleteResult;
}
