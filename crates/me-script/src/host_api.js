((call, checkAsync, nativeHost, colliderRefs = new WeakMap(), nativeNavigation = false) => {
    const freeze = Object.freeze;
    const hasOwn = Object.hasOwn;
    const isArray = Array.isArray;
    const isInteger = Number.isInteger;
    const stringifyJson = JSON.stringify;
    const parseJson = JSON.parse;
    const applyAssetHandler = Reflect.apply;
    const NativePromise = Promise;
    const promiseThen = Promise.prototype.then;
    const isFiniteNumber = Number.isFinite;
    const charCodeAt = Function.call.bind(String.prototype.charCodeAt);
    const keys = Object.keys;
    const getOwn = Object.getOwnPropertyDescriptor;
    const ownKeys = Reflect.ownKeys;
    const getProto = Object.getPrototypeOf;
    const plainObject = Object.prototype;
    const FNV64_OFFSET_BASIS = 0xcbf29ce484222325n;
    const FNV64_PRIME = 0x00000100000001b3n;
    const FNV64_MASK = 0xffffffffffffffffn;
    const DECIMAL_U64_RE = /^(?:0|[1-9][0-9]*)$/;
    const fnv1a64Byte = (hash, byte) => ((hash ^ BigInt(byte)) * FNV64_PRIME) & FNV64_MASK;
    const fnv1a64Hash = (name) => {
        if (typeof name !== "string") throw TypeError("shader property name must be a string");
        let hash = FNV64_OFFSET_BASIS;
        for (let i = 0; i < name.length; ++i) {
            let code = charCodeAt(name, i);
            if (code >= 0xd800 && code <= 0xdbff && i + 1 < name.length) {
                const low = charCodeAt(name, i + 1);
                if (low >= 0xdc00 && low <= 0xdfff) {
                    code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                    ++i;
                } else {
                    code = 0xfffd;
                }
            } else if (code >= 0xd800 && code <= 0xdfff) {
                code = 0xfffd;
            }
            if (code < 0x80) {
                hash = fnv1a64Byte(hash, code);
            } else if (code < 0x800) {
                hash = fnv1a64Byte(fnv1a64Byte(hash, 0xc0 | (code >> 6)), 0x80 | (code & 0x3f));
            } else if (code < 0x10000) {
                hash = fnv1a64Byte(fnv1a64Byte(fnv1a64Byte(hash, 0xe0 | (code >> 12)), 0x80 | ((code >> 6) & 0x3f)), 0x80 | (code & 0x3f));
            } else {
                hash = fnv1a64Byte(
                    fnv1a64Byte(
                        fnv1a64Byte(fnv1a64Byte(hash, 0xf0 | (code >> 18)), 0x80 | ((code >> 12) & 0x3f)),
                        0x80 | ((code >> 6) & 0x3f)
                    ),
                    0x80 | (code & 0x3f)
                );
            }
        }
        return hash;
    };
    const propertyToId = (name) => fnv1a64Hash(name).toString();
    const encodePropertyId = (nameOrId) => {
        if (typeof nameOrId === "bigint") {
            if (nameOrId < 0n || nameOrId > FNV64_MASK) throw RangeError("shader property id out of u64 range");
            return nameOrId.toString();
        }
        if (typeof nameOrId === "number") {
            if (!Number.isSafeInteger(nameOrId) || nameOrId < 0) throw RangeError("shader property id number must be a safe non-negative integer");
            return BigInt(nameOrId).toString();
        }
        if (typeof nameOrId === "string") {
            if (DECIMAL_U64_RE.test(nameOrId)) {
                if (BigInt(nameOrId) > FNV64_MASK) throw RangeError("shader property id out of u64 range");
                return nameOrId;
            }
            return propertyToId(nameOrId);
        }
        throw TypeError("shader property id must be a string, bigint, or safe non-negative integer");
    };
    const Shader = freeze({ propertyToId });
    const dataObject = (patch, minFields, maxFields) => {
        if (patch === null || typeof patch !== "object" || isArray(patch)) return null;
        try {
            const prototype = getProto(patch);
            if (prototype !== plainObject && prototype !== null) return null;
            const fields = ownKeys(patch);
            if (fields.length < minFields || fields.length > maxFields) return null;
            const data = { __proto__: null };
            for (let i = 0; i < fields.length; ++i) {
                const field = fields[i];
                if (typeof field !== "string") return null;
                const descriptor = getOwn(patch, field);
                if (!descriptor || !hasOwn(descriptor, "value")) return null;
                data[field] = descriptor.value;
            }
            return data;
        } catch { return null; }
    };
    const pendingEntities = new WeakMap();
    const pendingToken = Function.call.bind(WeakMap.prototype.get, pendingEntities);
    const savePending = Function.call.bind(WeakMap.prototype.set, pendingEntities);
    const runtimeTarget = target => {
        if (target === null || typeof target !== "object") return target;
        const token = pendingToken(target);
        if (token !== undefined) return token;
        try { return { __proto__: null, lo: target.lo, hi: target.hi, __meWorld: target.__meWorld }; }
        catch { return {}; }
    };
    const runtimeOptions = (options, create) => {
        if (options === null || typeof options !== "object" || isArray(options)) return options;
        try { return { __proto__: null, name: options.name, parent: runtimeTarget(options.parent), tag: create ? options.tag : undefined }; }
        catch { return null; }
    };
    const runtimeRequest = result => {
        if (result.ok) {
            const pending = freeze({});
            savePending(pending, result.pending);
            result.pending = pending;
        }
        return freeze(result);
    };
    const entityResult = result => {
        if (result === null) return null;
        if (result.ok) freeze(result.entity);
        return freeze(result);
    };
    const asyncHandlerPrototype = getProto(async () => {});
    const asyncGeneratorPrototype = getProto(async function* () {});
    const encodeMessage = (data = null) => {
        let nodes = 0;
        let result = "";
        let bytes = 0;
        const append = text => {
            for (let i = 0; i < text.length; ++i) {
                const code = charCodeAt(text, i);
                bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : 3;
                if (code >= 0xd800 && code <= 0xdbff) { bytes += 1; ++i; }
            }
            if (bytes > 4096) throw new RangeError("Script message exceeds 4096 bytes");
            result += text;
        };
        const string = value => {
            if (value.length > 4096) throw new RangeError("Script message exceeds 4096 bytes");
            append(stringifyJson(value));
        };
        const visit = (value, depth) => {
            if (++nodes > 128 || depth > 8) throw new RangeError("Script message has too many values or levels");
            if (value === null || typeof value === "boolean" || isFiniteNumber(value)) { append(stringifyJson(value)); return; }
            if (typeof value === "string") { string(value); return; }
            if (typeof value !== "object") throw new TypeError("Script messages require JSON data");
            const array = isArray(value);
            if (!array) {
                const proto = getProto(value);
                if (proto !== plainObject && proto !== null) throw new TypeError("Script messages require plain objects");
            }
            const properties = array ? null : keys(value);
            const length = array ? value.length : properties.length;
            if (length > 128) throw new RangeError("Script message has too many values");
            append(array ? "[" : "{");
            for (let i = 0; i < length; ++i) {
                if (i) append(",");
                const key = array ? i : properties[i];
                const property = getOwn(value, key);
                if (!property || !hasOwn(property, "value")) throw new TypeError("Script messages require own data values");
                if (!array) { string(key); append(":"); }
                visit(property.value, depth + 1);
            }
            append(array ? "]" : "}");
        };
        visit(data, 0);
        return result;
    };
    const contactRequest = (target, options) => {
        const isRecord = value => value !== null && typeof value === "object" && !isArray(value);
        const u32 = value => isInteger(value) && value >= 0 && value <= 0xffffffff;
        const i32 = value => isInteger(value) && value >= -0x80000000 && value <= 0x7fffffff;
        const entity = value => {
            if (!isRecord(value)) return undefined;
            const { lo, hi } = value;
            return u32(lo) && u32(hi) ? { lo, hi } : undefined;
        };
        try {
            const own = entity(target);
            if (!own || (options !== undefined && !isRecord(options))) return [];
            const { selfSlot, otherEntity, layerMask = 0xffffffff } = options ?? {};
            const other = entity(otherEntity);
            if (!u32(layerMask) || (otherEntity !== undefined && !other)) return [];
            if (selfSlot === undefined) return [own, other, [layerMask]];
            if (!isRecord(selfSlot)) return [];
            const kind = selfSlot.kind;
            if (kind === "single") return [own, other, [layerMask, null]];
            if (kind !== "chunk") return [];
            const { x, y } = selfSlot;
            return i32(x) && i32(y) ? [own, other, [layerMask, x, y]] : [];
        } catch {
            return [];
        }
    };
    const colliderToken = colliderRefs.get.bind(colliderRefs);
    const saveColliderToken = colliderRefs.set.bind(colliderRefs);
    const entityParts = (entity) => {
        if (entity !== null && typeof entity === "object") {
            const { lo, hi } = entity;
            if (isInteger(lo) && isInteger(hi) && lo >= 0 && hi >= 0 && lo <= 0xffffffff && hi <= 0xffffffff) return [lo, hi];
        }
        throw new TypeError("expected an EntityId");
    };
    const coordinatePair = (point) => {
        try {
            return isArray(point) && point.length === 2 && hasOwn(point, 0) && hasOwn(point, 1) ? [point[0], point[1]] : null;
        } catch {
            return null;
        }
    };
    const freezeSweepHit = (hit) => {
        if (hit === null) return null;
        freeze(hit.entity);
        freeze(hit.center);
        freeze(hit.normal);
        return freeze(hit);
    };
    if (checkAsync) {
        const apply = Reflect.apply;
        const guard = (owner, key) => {
            if (!owner || typeof owner[key] !== "function") return;
            Object.defineProperty(owner, key, { value: new Proxy(owner[key], {
                apply(fn, receiver, args) {
                    checkAsync(key);
                    return apply(fn, receiver, args);
                },
            }) });
        };
        guard(globalThis, "queueMicrotask");
        guard(globalThis.FinalizationRegistry?.prototype, "register");
    }
    const createAsyncHandle = (token, channel, options, start) => {
        const opts = options && typeof options === "object" ? options : {};
        const { onProgress, onComplete, onError } = opts;
        let progress = 0;
        let status = "pending";
        let settled = false;
        let resolvedValue;
        let rejectedError;
        let deferredPromise = null;
        let resolveFn = null;
        let rejectFn = null;
        const settle = (ok, payload) => {
            if (settled) return false;
            settled = true;
            status = ok ? "complete" : payload?.code === "canceled" ? "canceled" : "failed";
            if (ok) {
                progress = 1;
                resolvedValue = payload;
                if (resolveFn) { resolveFn(payload); return true; }
            } else {
                rejectedError = payload;
                if (rejectFn) { rejectFn(payload); return true; }
            }
            return false;
        };
        const id = start((kind, payload, ctx) => {
            if (kind === "progress") {
                if (status === "pending") status = "loading";
                if (typeof payload.progress === "number" && payload.progress > progress) {
                    progress = payload.progress > 1 ? 1 : payload.progress;
                }
                if (typeof onProgress === "function") onProgress(progress, freeze(payload), ctx);
                return false;
            }
            if (kind === "preloadDone" || kind === "sceneDone") {
                const frozen = freeze(payload);
                const woke = settle(true, frozen);
                if (typeof onComplete === "function") onComplete(frozen, ctx);
                return woke;
            }
            const err = freeze(payload);
            const woke = settle(false, err);
            if (typeof onError === "function") onError(err, ctx);
            return woke;
        });
        return freeze({
            get id() { return id; },
            get progress() { return progress; },
            get status() { return status; },
            get promise() {
                if (!deferredPromise) {
                    deferredPromise = settled
                        ? (status === "complete" ? NativePromise.resolve(resolvedValue) : NativePromise.reject(rejectedError))
                        : new NativePromise((resolve, reject) => { resolveFn = resolve; rejectFn = reject; });
                }
                return deferredPromise;
            },
            cancel: () => call(token, "asyncLoad.cancel", id, channel),
            activate: () => call(token, "asyncLoad.activate", id, channel),
        });
    };
    const assetReader = (token, kind) => (reference, handlers = {}) => {
        if (typeof reference !== "string") throw new TypeError("Expected a script asset GUID or path");
        const { onSuccess, onError, onComplete } = handlers;
        for (const handler of [onSuccess, onError, onComplete]) {
            if (handler === undefined) continue;
            if (typeof handler !== "function") throw new TypeError("Expected a script asset handler function");
            const prototype = getProto(handler);
            if (prototype === asyncHandlerPrototype || prototype === asyncGeneratorPrototype) throw new TypeError("Script asset handlers must execute synchronously");
        }
        const invoke = (handler, receiver, args) => {
            if (handler === undefined) return;
            const result = applyAssetHandler(handler, receiver, args);
            if (result instanceof NativePromise) {
                void applyAssetHandler(promiseThen, result, [undefined, () => {}]);
                throw new TypeError("Script asset handlers must execute synchronously");
            }
        };
        const id = call(token, "asset." + kind, reference, function (ctx, code, message, text) {
            let value = text;
            if (!code && kind === "readJson") {
                try { value = parseJson(text); }
                catch { code = "invalidJson"; message = "Script asset contains invalid JSON"; }
            }
            try {
                if (code) invoke(onError, this, [freeze({ code, message }), ctx]);
                else invoke(onSuccess, this, [value, ctx]);
            } finally { invoke(onComplete, this, [ctx]); }
        });
        return freeze({ cancel: () => call(0, "asset.cancel", id) });
    };
    const MAX_SAVE_DATA_BYTES = 512 * 1024;
    const MAX_SAVE_THUMBNAIL_BYTES = 256 * 1024;
    const utf8Length = (text) => {
        let bytes = 0;
        for (let i = 0; i < text.length; ++i) {
            const code = charCodeAt(text, i);
            bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : 3;
            if (code >= 0xd800 && code <= 0xdbff) { bytes += 1; ++i; }
        }
        return bytes;
    };
    const isU32 = (value) => isInteger(value) && value >= 0 && value <= 0xffffffff;
    const saveSlotFail = (code, message) => freeze({ ok: false, error: freeze({ code, message }) });
    const encodeSaveJson = (data) => {
        const seen = new Set();
        const visit = (value, depth) => {
            if (depth > 64) throw new RangeError("Save slot data exceeds maximum nesting depth");
            if (value === null || typeof value === "boolean") return;
            if (typeof value === "number") {
                if (!isFiniteNumber(value)) throw new TypeError("Save slot data requires finite numbers");
                return;
            }
            if (typeof value === "string") return;
            if (typeof value !== "object") throw new TypeError("Save slot data must be JSON-compatible");
            if (seen.has(value)) throw new TypeError("Save slot data cannot contain circular references");
            seen.add(value);
            if (isArray(value)) {
                for (let i = 0; i < value.length; ++i) {
                    const prop = getOwn(value, i);
                    if (!prop || !hasOwn(prop, "value")) throw new TypeError("Save slot arrays require own data elements");
                    visit(prop.value, depth + 1);
                }
            } else {
                const proto = getProto(value);
                if (proto !== plainObject && proto !== null) throw new TypeError("Save slot objects must be plain objects");
                const props = keys(value);
                for (let i = 0; i < props.length; ++i) {
                    const prop = getOwn(value, props[i]);
                    if (!prop || !hasOwn(prop, "value")) throw new TypeError("Save slot objects require own data properties");
                    visit(prop.value, depth + 1);
                }
            }
            seen.delete(value);
        };
        visit(data, 0);
        const text = stringifyJson(data);
        if (typeof text !== "string") throw new TypeError("Save slot data must be JSON-compatible");
        if (utf8Length(text) > MAX_SAVE_DATA_BYTES) throw new RangeError("Save slot data exceeds 512 KiB");
        return text;
    };
    const normalizeThumbnail = (value) => {
        if (value === undefined || value === null) return null;
        if (value instanceof ArrayBuffer) {
            if (value.byteLength > MAX_SAVE_THUMBNAIL_BYTES) return { error: saveSlotFail("tooLarge", "Save slot thumbnail exceeds 256 KiB") };
            return value.byteLength === 0 ? null : new Uint8Array(value.slice(0));
        }
        if (ArrayBuffer.isView(value) && value instanceof Uint8Array) {
            if (value.byteLength > MAX_SAVE_THUMBNAIL_BYTES) return { error: saveSlotFail("tooLarge", "Save slot thumbnail exceeds 256 KiB") };
            return value.byteLength === 0 ? null : new Uint8Array(value);
        }
        return { error: saveSlotFail("invalidData", "Save slot thumbnail must be a Uint8Array, ArrayBuffer, or null") };
    };
    const saveSlots = (token) => freeze({
        list(options) {
            const includeThumbnail = options !== null && typeof options === "object" && options.includeThumbnail === true;
            const items = call(token, "saveSlot.list", includeThumbnail);
            if (!isArray(items)) return freeze([]);
            for (let i = 0; i < items.length; ++i) freeze(items[i]);
            return freeze(items);
        },
        save(slot, data, options) {
            if (typeof slot !== "string") return saveSlotFail("invalidSlot", "Save slot name must be a string");
            if (options !== undefined && options !== null && (typeof options !== "object" || isArray(options))) {
                return saveSlotFail("invalidData", "Save slot options must be an object");
            }
            let encoded;
            try { encoded = encodeSaveJson(data); }
            catch (error) {
                return saveSlotFail(error instanceof RangeError ? "tooLarge" : "invalidData", String(error?.message ?? error));
            }
            const opts = options ?? {};
            const schemaVersion = opts.schemaVersion === undefined ? 1 : opts.schemaVersion;
            if (!isU32(schemaVersion)) return saveSlotFail("invalidData", "Save slot schemaVersion must be an unsigned 32-bit integer");
            const appVersion = opts.appVersion === undefined ? null : opts.appVersion;
            if (appVersion !== null && typeof appVersion !== "string") return saveSlotFail("invalidData", "Save slot appVersion must be a string or null");
            const thumb = normalizeThumbnail(opts.thumbnail);
            if (thumb !== null && !(thumb instanceof Uint8Array)) return thumb.error;
            const result = call(token, "saveSlot.save", slot, { data: encoded, schemaVersion, appVersion, thumbnail: thumb });
            if (result && result.ok) {
                freeze(result.meta);
                return freeze(result);
            }
            if (result && result.error) freeze(result.error);
            return freeze(result);
        },
        load(slot, options) {
            if (typeof slot !== "string") return saveSlotFail("invalidSlot", "Save slot name must be a string");
            if (options !== undefined && options !== null && (typeof options !== "object" || isArray(options))) {
                return saveSlotFail("invalidData", "Save slot options must be an object");
            }
            const opts = options ?? {};
            const includeThumbnail = opts.includeThumbnail === true;
            const hasTarget = opts.targetVersion !== undefined;
            if (hasTarget && !isU32(opts.targetVersion)) return saveSlotFail("invalidData", "Save slot targetVersion must be an unsigned 32-bit integer");
            const result = call(token, "saveSlot.load", slot, includeThumbnail);
            if (!result || !result.ok) {
                if (result && result.error) freeze(result.error);
                return freeze(result);
            }
            let data;
            try { data = parseJson(result.dataJson); }
            catch { return saveSlotFail("corrupted", "Save slot JSON payload could not be parsed"); }
            let meta = result.meta;
            const fromVersion = meta.schemaVersion;
            let migrated = false;
            if (hasTarget) {
                if (fromVersion > opts.targetVersion) {
                    return saveSlotFail("versionTooNew", `Save slot schema v${fromVersion} is newer than target v${opts.targetVersion}`);
                }
                if (fromVersion < opts.targetVersion) {
                    const migrate = opts.migrate;
                    if (typeof migrate !== "function") {
                        return saveSlotFail("migrationFailed", "No migration hook provided for schema upgrade");
                    }
                    const proto = getProto(migrate);
                    if (proto === asyncHandlerPrototype || proto === asyncGeneratorPrototype) {
                        return saveSlotFail("migrationFailed", "Save slot migration hook must execute synchronously");
                    }
                    let nextData;
                    try {
                        nextData = applyAssetHandler(migrate, undefined, [data, fromVersion, opts.targetVersion, freeze({ ...meta })]);
                    } catch (error) {
                        return saveSlotFail("migrationFailed", String(error?.message ?? error));
                    }
                    if (nextData instanceof NativePromise) {
                        void applyAssetHandler(promiseThen, nextData, [undefined, () => {}]);
                        return saveSlotFail("migrationFailed", "Save slot migration hook must execute synchronously");
                    }
                    let nextJson;
                    try { nextJson = encodeSaveJson(nextData); }
                    catch (error) {
                        return saveSlotFail("migrationFailed", String(error?.message ?? error));
                    }
                    data = parseJson(nextJson);
                    meta = { ...meta, schemaVersion: opts.targetVersion };
                    migrated = true;
                }
            }
            freeze(meta);
            return freeze({ ok: true, data, meta, migrated, fromVersion, recoveredFromBackup: meta.recoveredFromBackup });
        },
        delete(slot) {
            if (typeof slot !== "string") return saveSlotFail("invalidSlot", "Save slot name must be a string");
            const result = call(token, "saveSlot.delete", slot);
            if (result && !result.ok && result.error) freeze(result.error);
            return freeze(result);
        },
    });
    const actionInput = (token) => {
        const invoke = (op) => (...args) => call(token, "input." + op, args);
        return freeze({
            isActionPressed: invoke("isActionPressed"),
            wasActionJustPressed: invoke("wasActionJustPressed"),
            wasActionJustReleased: invoke("wasActionJustReleased"),
            wasActionJustCanceled: invoke("wasActionJustCanceled"),
            isActionMapEnabled: invoke("isActionMapEnabled"),
            getActionBindingLabel: invoke("getActionBindingLabel"),
            getActionBindingState: (...args) => freeze(call(token, "input.getActionBindingState", args)),
            getRebindState: () => freeze(call(token, "input.getRebindState", [])),
            hasCorruptInputOverrides: invoke("hasCorruptInputOverrides"),
            setActionMapEnabled: invoke("setActionMapEnabled"),
            startInteractiveRebind: invoke("startInteractiveRebind"),
            cancelInteractiveRebind: invoke("cancelInteractiveRebind"),
            resolveRebindConflict: invoke("resolveRebindConflict"),
            bindAction: invoke("bindAction"),
            resetActionBindings: invoke("resetActionBindings"),
            resetActionMapBindings: invoke("resetActionMapBindings"),
            saveInputOverrides: invoke("saveInputOverrides"),
        });
    };
    const waits = new WeakMap();
    const waitForSeconds = (seconds, options) => {
        if (!isFiniteNumber(seconds) || seconds < 0 || seconds > 3600) throw new RangeError("Expected a wait from 0 to 3600 seconds");
        const wait = freeze({ seconds });
        waits.set(wait, options?.unscaled === true);
        return wait;
    };
    const scheduleTimer = (token, handler, seconds, repeat, unscaled) => {
        if (typeof handler !== "function") throw new TypeError("Expected a timer callback");
        const prototype = getProto(handler);
        if (prototype === asyncHandlerPrototype || prototype === asyncGeneratorPrototype) throw new TypeError("Timer callbacks must execute synchronously");
        return call(token, "setCallbackTimer", seconds, (repeat ? 1 : 0) | (unscaled ? 2 : 0), handler);
    };
    const startCoroutine = (token, script) => {
        if (typeof script === "function" && [asyncHandlerPrototype, asyncGeneratorPrototype].includes(getProto(script))) throw new TypeError("Expected a synchronous coroutine");
        let iterator;
        let timer = scheduleTimer(token, resume, 0, false, false);
        if (timer === null) return null;
        return freeze({ cancel: () => timer !== null && call(0, "cancelTimer", timer) });

        function resume(ctx) {
            timer = null;
            iterator ??= typeof script === "function" ? applyAssetHandler(script, this, [ctx]) : script;
            if (iterator[Symbol.asyncIterator]) throw new TypeError("Expected a synchronous coroutine");
            const result = iterator.next(ctx);
            if (result instanceof NativePromise) void applyAssetHandler(promiseThen, result, [undefined, () => {}]);
            if (typeof result?.done !== "boolean") throw new TypeError("Expected a synchronous coroutine");
            if (result.done) return;
            const wait = result.value;
            if (wait !== undefined && !waits.has(wait)) throw new TypeError("Expected WaitForSeconds or an empty yield");
            timer = scheduleTimer(0, resume, wait?.seconds ?? 0, false, waits.get(wait) ?? false);
            if (timer === null) throw new RangeError("Coroutine could not schedule its next turn");
        }
    };
    const methods = (token, entity, extras) => {
        const write = (op) => (...args) => {
            const target = args.length === 1 ? entity : args[0];
            call(token, op, target, args.length === 1 ? args[0] : args[1]);
        };
        const controlWrite = (op) => (target, value, notify) => call(token, op, target, value, notify);
        const scopedWrite = (op) => entity === undefined ? controlWrite(op) : write(op);
        const read = (op) => (target = entity) => call(token, op, target);
        const pointVelocity = (op) => (...args) => {
            if (args.length !== 1 && args.length !== 2) return null;
            const target = args.length === 1 ? entity : args[0] ?? null;
            if (args.length === 2 && (target === null || typeof target !== "object")) return null;
            try { if (isArray(target)) return null; } catch { return null; }
            const point = coordinatePair(args[args.length - 1]);
            if (point === null || typeof point[0] !== "number" || typeof point[1] !== "number") return null;
            return call(token, op, target, point);
        };
        const frozenRead = (op) => (target = entity) => {
            const snapshot = call(token, op, target);
            return snapshot === null ? null : freeze(snapshot);
        };
        const getDropZone = (target = entity) => {
            const zone = call(token, "getDropZone", target);
            if (zone === null) return null;
            freeze(zone.acceptedChannels);
            return freeze(zone);
        };
        const setDragPayload = (...args) => {
            const local = entity !== undefined && args.length === 2;
            const [target, tag, quantity] = local ? [entity, ...args] : args;
            call(token, "setDragPayload", target, tag, quantity);
        };
        const jointRead = (op) => (target = entity) => {
            const joint = call(token, op, target);
            if (joint === null) return null;
            freeze(joint.localAnchorA);
            freeze(joint.localAnchorB);
            for (const key of [
                "referenceRotation", "localAxisA", "localAxisB", "localSecondaryAxisA", "localSecondaryAxisB",
                "linearLimitX", "linearLimitY", "linearLimitZ",
                "angularLimitXDeg", "angularLimitYDeg", "angularLimitZDeg",
                "targetPosition", "targetVelocity", "targetRotationDeg", "targetAngularVelocityDeg",
                "xDrive", "yDrive", "zDrive", "angularXDrive", "angularYDrive", "angularZDrive",
            ]) {
                if (joint[key] !== undefined) freeze(joint[key]);
            }
            for (const key of ["currentLinearOffset", "currentAngularOffsetDeg", "connectedEntity"]) {
                if (joint[key] !== undefined && joint[key] !== null) freeze(joint[key]);
            }
            return freeze(joint);
        };
        const setCameraFollowTarget = (...args) => {
            const local = entity !== undefined && (args.length <= 1 || (args.length === 2 && (typeof args[1] === "string" || args[1] === undefined)));
            if (local) call(token, "setCameraFollowTarget", entity, args[0], args[1]);
            else call(token, "setCameraFollowTarget", args[0], args[1], args[2]);
        };
        return {
            instantiatePrefab: (path, options) => freeze(call(token, "instantiatePrefab", path, options)),
            getPrefabSpawnResult: requestId => entityResult(call(token, "getPrefabSpawnResult", requestId)),
            createEntity: options => runtimeRequest(call(token, "createEntity", runtimeOptions(options, true))),
            cloneEntity: (source, options) => runtimeRequest(call(token, "cloneEntity", runtimeTarget(source), runtimeOptions(options, false))),
            getEntityCreateResult: requestId => entityResult(call(token, "getEntityCreateResult", requestId)),
            destroyEntity: (target = entity) => freeze(call(token, "destroyEntity", runtimeTarget(target))),
            setEntityParent: (target, parent) => freeze(call(token, "setEntityParent", runtimeTarget(target), runtimeTarget(parent))),
            addComponent: (target, kind) => freeze(call(token, "addComponent", runtimeTarget(target), kind)),
            removeComponent: (target, kind) => freeze(call(token, "removeComponent", runtimeTarget(target), kind)),
            hasComponent: (...args) => args.length === 1
                ? call(token, "hasComponent", entity, args[0])
                : call(token, "hasComponent", runtimeTarget(args[0]), args[1]),
            findEntityWithTag(tag) {
                const result = call(token, "findEntityWithTag", tag);
                return result === null ? null : freeze(result);
            },
            findEntitiesWithTag(tag) {
                const result = call(token, "findEntitiesWithTag", tag);
                for (let i = 0; i < result.length; ++i) freeze(result[i]);
                return freeze(result);
            },
            getColliderRef2D(target) {
                const [lo, hi] = entityParts(target);
                const id = call(token, "getColliderRef2D", lo, hi);
                if (id === null) return null;
                const reference = freeze({});
                saveColliderToken(reference, id);
                return reference;
            },
            ignoreCollision2D(a, b, ignore = true) {
                const first = colliderToken(a);
                const second = colliderToken(b);
                if (first === undefined || second === undefined) throw new TypeError("expected two ScriptColliderRef2D references");
                if (typeof ignore !== "boolean") throw new TypeError("ignore must be a boolean");
                return call(token, "ignoreCollision2D", first, second, ignore);
            },
            resizeRenderTexture: (rt, width, height) => call(token, "resizeRenderTexture", rt, width, height),
            getRenderTextureSize: (rt) => {
                const size = call(token, "getRenderTextureSize", rt);
                return size === null ? null : freeze(size);
            },
            localization: freeze({
                getLocale: () => call(token, "localization.getLocale"),
                getSupportedLocales: () => freeze(call(token, "localization.getSupportedLocales")),
                setLocale: (tag) => call(token, "localization.setLocale", tag),
                resolve: (key, params) => call(token, "localization.resolve", key, params),
            }),
            androidPermissions: freeze({
                getStatus: (name) => call(token, "androidPermissions.getStatus", name),
                request: (name) => call(token, "androidPermissions.request", name),
            }),
            framePacing: freeze({
                getTargetFrameRate: () => call(token, "framePacing.getTargetFrameRate"),
                setTargetFrameRate: (rate) => call(token, "framePacing.setTargetFrameRate", rate),
                getVSync: () => call(token, "framePacing.getVSync"),
                setVSync: (enabled) => call(token, "framePacing.setVSync", enabled),
            }),
            quality: freeze({
                getLevel: () => call(token, "quality.getLevel"),
                getLevelCount: () => call(token, "quality.getLevelCount"),
                getLevelName: (index) => call(token, "quality.getLevelName", index),
                getLevelNames: () => freeze(call(token, "quality.getLevelNames")),
                setLevel: (level) => call(token, "quality.setLevel", level),
            }),
            uiText: freeze({
                setLocalizationKey: write("uiText.setLocalizationKey"),
                setLocalizationParam: (...args) => args.length === 2
                    ? call(token, "uiText.setLocalizationParam", entity, args[0], args[1])
                    : call(token, "uiText.setLocalizationParam", args[0], args[1], args[2]),
                clearLocalizationParams: (target = entity) => call(token, "uiText.clearLocalizationParams", target),
            }),
            input: actionInput(token),
            audio: freeze({
                getGroupVolume: (group) => call(token, "audio.getGroupVolume", group),
                isGroupMuted: (group) => call(token, "audio.isGroupMuted", group),
                setGroupVolume: (group, volume, fadeSeconds) => call(token, "audio.setGroupVolume", group, volume, fadeSeconds),
                setGroupMuted: (group, muted, fadeSeconds) => call(token, "audio.setGroupMuted", group, muted, fadeSeconds),
                getActiveSnapshot: () => call(token, "audio.getActiveSnapshot"),
                getActiveSnapshotId: () => call(token, "audio.getActiveSnapshotId"),
                isSnapshotTransitioning: () => call(token, "audio.isSnapshotTransitioning"),
                transitionToSnapshot: (snapshot, durationSeconds, curve) => call(token, "audio.transitionToSnapshot", snapshot, durationSeconds, curve),
                ...(nativeHost ? { getClipDuration2D: (target) => call(token, "audio.getClipDuration2D", target) } : {}),
                playOneShot2D: (target, volumeScale) => call(token, "audio.playOneShot2D", target, volumeScale),
                ...(nativeHost ? {
                    getGroupEffect: (group, effect) => freeze(call(token, "audio.getGroupEffect", group, effect)),
                    setGroupEffect: (group, effect, patch) => call(token, "audio.setGroupEffect", group, effect, dataObject(patch, 1, 5)),
                    playVoice2D: (target, slot, volume = 1, loop = false) => typeof loop === "boolean" &&
                        call(token, loop ? "audio.loopVoice2D" : "audio.playVoice2D", target, slot, volume),
                    playVoice3D(target, slot, position, options = {}) {
                        if (options === null || typeof options !== "object" || isArray(options)) return false;
                        const { volume = 1, loop = false, minDistance = 1, maxDistance = 40, doppler = false, occlusion } = options;
                        const occlusionData = occlusion === undefined ? undefined : dataObject(occlusion, 0, 3);
                        if (occlusionData === null) return false;
                        return call(token, "audio.playVoice3D", target, slot, [position, volume, loop, minDistance, maxDistance, doppler, occlusionData]);
                    },
                    updateVoice2D: (slot, volume, loop) => call(token, "audio.updateVoice2D", slot, volume, loop),
                    pauseVoice2D: (slot) => call(token, "audio.pauseVoice2D", slot),
                    resumeVoice2D: (slot) => call(token, "audio.resumeVoice2D", slot),
                    stopVoice2D: (slot) => call(token, "audio.stopVoice2D", slot),
                    getVoiceState2D: (slot) => call(token, "audio.getVoiceState2D", slot),
                    updateVoice: (slot, volume, loop) => call(token, "audio.updateVoice2D", slot, volume, loop),
                    pauseVoice: (slot) => call(token, "audio.pauseVoice2D", slot),
                    resumeVoice: (slot) => call(token, "audio.resumeVoice2D", slot),
                    stopVoice: (slot) => call(token, "audio.stopVoice2D", slot),
                    getVoiceState: (slot) => call(token, "audio.getVoiceState2D", slot),
                    setVoicePitch: (slot, pitch) => call(token, "audio.setVoicePitch", slot, pitch),
                    fadeVoice: (slot, gain, seconds, fromGain) => call(token, "audio.fadeVoice", slot, gain, [seconds, fromGain]),
                    fadeInVoice: (slot, seconds) => call(token, "audio.fadeVoice", slot, 1, [seconds, 0]),
                    fadeOutVoice: (slot, seconds) => call(token, "audio.fadeVoice", slot, 0, [seconds, undefined]),
                    seekVoice: (slot, seconds) => call(token, "audio.seekVoice", slot, seconds),
                    getVoicePosition: (slot) => call(token, "audio.getVoicePosition", slot),
                    setVoiceSpatial: (slot, position, minDistance = 1, maxDistance = 40, resetMotion = false) => typeof resetMotion === "boolean" &&
                        call(token, "audio.setVoiceSpatial", slot, position, [minDistance, maxDistance, resetMotion]),
                } : {}),
                getSourceOutputGroup: (target) => call(token, "audio.getSourceOutputGroup", target),
                setSourceOutputGroup(...args) {
                    if (args.length === 1) return call(token, "audio.setSourceOutputGroup", undefined, args[0]);
                    if (args.length === 2) return call(token, "audio.setSourceOutputGroup", args[0], args[1]);
                    return false;
                },
            }),
            storage: freeze({
                getItem: key => call(token, "scene.storageGet", key),
                setItem: (key, value) => call(token, "scene.storageSet", key, value),
                keys: () => freeze(call(token, "scene.storageKeys")),
                clear: () => call(token, "scene.storageClear"),
                slots: saveSlots(token),
            }),
            getPlatform: () => call(token, "scene.platform"),
            scene: freeze({
                getSessionValue: key => call(token, "scene.getSessionValue", key),
                setSessionValue: (key, value) => call(token, "scene.setSessionValue", key, value),
                load: (path) => call(token, "scene.load", path),
                loadByIndex: (index) => call(token, "scene.loadByIndex", index),
                loadAsync: (target, options) => createAsyncHandle(token, "scene", options, cb => {
                    const opts = options && typeof options === "object" ? options : {};
                    return call(token, "asyncLoad.scene", target, { additive: opts.additive === true, activateOnReady: opts.activateOnReady !== false }, cb);
                }),
                loadAdditive: (path) => call(token, "scene.loadAdditive", path),
                loadAdditiveByIndex: (index) => call(token, "scene.loadAdditiveByIndex", index),
                unloadAdditive: (path) => call(token, "scene.unloadAdditive", path),
                current: () => freeze(call(token, "scene.current")),
                additive: () => freeze(call(token, "scene.additive")),
                lastError: () => freeze(call(token, "scene.lastError")),
            }),
            getTimeScale: () => call(token, "getTimeScale"),
            setTimeScale: scale => call(token, "setTimeScale", scale),
            setTimeout: (handler, milliseconds = 0, options) => scheduleTimer(token, handler, isFiniteNumber(milliseconds) ? milliseconds / 1000 : NaN, false, options?.unscaled === true),
            setInterval: (handler, milliseconds = 1, options) => scheduleTimer(token, handler, isFiniteNumber(milliseconds) ? milliseconds / 1000 : NaN, true, options?.unscaled === true),
            clearTimeout: id => call(token, "cancelTimer", id),
            clearInterval: id => call(token, "cancelTimer", id),
            startCoroutine: script => startCoroutine(token, script),
            WaitForSeconds: waitForSeconds,
            setCameraFollowTarget,
            snapCameraFollow: (camera = entity) => call(token, "snapCameraFollow", camera),
            setCameraFollowOffset: scopedWrite("setCameraFollowOffset"),
            setCameraFollowBounds: scopedWrite("setCameraFollowBounds"),
            findEntityByName(name) {
                const entity = call(token, "findEntityByName", name);
                return entity === null ? null : freeze(entity);
            },
            getNodeInfo(target = entity) {
                const node = call(token, "getNodeInfo", target);
                if (node === null) return null;
                if (node.parent !== null) freeze(node.parent);
                if (node.imageColor !== null) freeze(node.imageColor);
                if (node.textColor !== null) freeze(node.textColor);
                if (node.animation != null) freeze(node.animation);
                for (let i = 0; i < node.children.length; i++) freeze(node.children[i]);
                freeze(node.children);
                return freeze(node);
            },
            getAnchoredPosition: frozenRead("getAnchoredPosition"),
            setAnchoredPosition: write("setAnchoredPosition"),
            getRectSizeDelta: frozenRead("getRectSizeDelta"),
            setRectSizeDelta: write("setRectSizeDelta"),
            getRectAnchorMin: frozenRead("getRectAnchorMin"),
            setRectAnchorMin: write("setRectAnchorMin"),
            getRectAnchorMax: frozenRead("getRectAnchorMax"),
            setRectAnchorMax: write("setRectAnchorMax"),
            getRectPivot: frozenRead("getRectPivot"),
            setRectPivot: write("setRectPivot"),
            getFixedRect: frozenRead("getFixedRect"),
            setFixedRect: write("setFixedRect"),
            getRectRotation: read("getRectRotation"),
            setRectRotation: write("setRectRotation"),
            raycastCanvasAll(screenPoint) {
                const hits = call(token, "raycastCanvasAll", coordinatePair(screenPoint));
                for (let i = 0; i < hits.length; i++) {
                    freeze(hits[i].entity);
                    freeze(hits[i].canvas);
                    freeze(hits[i]);
                }
                return freeze(hits);
            },
            forceUpdateCanvases: () => call(token, "forceUpdateCanvases"),
            getScrollRectNormalizedPosition: (target) => freeze(call(token, "getScrollRectNormalizedPosition", target)),
            setScrollRectNormalizedPosition: (target, x, y) => call(token, "setScrollRectNormalizedPosition", target, x, y),
            getCanvasLayoutRect(target) {
                const rect = call(token, "getCanvasLayoutRect", target);
                if (rect === null) return null;
                freeze(rect.local);
                freeze(rect.parent);
                return freeze(rect);
            },
            screenPointToLocalPointInRectangle(target, screenPoint) {
                return freeze(call(token, "screenPointToLocalPointInRectangle", target, coordinatePair(screenPoint)));
            },
            rectangleContainsScreenPoint(target, screenPoint) {
                return call(token, "rectangleContainsScreenPoint", target, coordinatePair(screenPoint));
            },
            getTransform: read("getTransform"),
            getText: read("getText"),
            getSpriteOrder: read("getSpriteOrder"),
            getSpriteColor: read("getSpriteColor"),
            getSliderValue: read("getSliderValue"),
            getSliderMinValue: read("getSliderMinValue"),
            getSliderMaxValue: read("getSliderMaxValue"),
            getSliderInteractable: read("getSliderInteractable"),
            setSliderInteractable: write("setSliderInteractable"),
            getToggleOn: read("getToggleOn"),
            getToggleInteractable: read("getToggleInteractable"),
            setToggleInteractable: write("setToggleInteractable"),
            getDropdownValue: read("getDropdownValue"),
            getDropdownInteractable: read("getDropdownInteractable"),
            setDropdownInteractable: write("setDropdownInteractable"),
            getInputFieldText: read("getInputFieldText"),
            setInputFieldText: write("setInputFieldText"),
            getInputFieldReadOnly: read("getInputFieldReadOnly"),
            setInputFieldReadOnly: write("setInputFieldReadOnly"),
            getInputFieldInteractable: read("getInputFieldInteractable"),
            setInputFieldInteractable: write("setInputFieldInteractable"),
            getProgressBarValue: read("getProgressBarValue"),
            setProgressBarValue: write("setProgressBarValue"),
            getProgressBarNormalizedValue: read("getProgressBarNormalizedValue"),
            getProgressBarMinValue: read("getProgressBarMinValue"),
            setProgressBarMinValue: write("setProgressBarMinValue"),
            getProgressBarMaxValue: read("getProgressBarMaxValue"),
            setProgressBarMaxValue: write("setProgressBarMaxValue"),
            getTextColor: frozenRead("getTextColor"),
            getTextFontSize: read("getTextFontSize"),
            setTextFontSize: write("setTextFontSize"),
            getTextRichText: read("getTextRichText"),
            setTextRichText: write("setTextRichText"),
            getTextCharacterSpacing: read("getTextCharacterSpacing"),
            setTextCharacterSpacing: write("setTextCharacterSpacing"),
            getImageFlipX: read("getImageFlipX"),
            setImageFlipX: write("setImageFlipX"),
            getImageFlipY: read("getImageFlipY"),
            setImageFlipY: write("setImageFlipY"),
            getImageCornerRadius: read("getImageCornerRadius"),
            setImageCornerRadius: write("setImageCornerRadius"),
            getImageRaycastTarget: read("getImageRaycastTarget"),
            setImageRaycastTarget: write("setImageRaycastTarget"),
            getImageFill: frozenRead("getImageFill"),
            getImageFillAmount: read("getImageFillAmount"),
            getImageColor: frozenRead("getImageColor"),
            getButtonInteractable: read("getButtonInteractable"),
            getMeshRendererEnabled: read("getMeshRendererEnabled"),
            getMaterialBaseColor: frozenRead("getMaterialBaseColor"),
            setImageFill: scopedWrite("setImageFill"),
            setImageFillAmount: scopedWrite("setImageFillAmount"),
            getDragSource: frozenRead("getDragSource"),
            setDragSourceInteractable: scopedWrite("setDragSourceInteractable"),
            setDragChannel: scopedWrite("setDragChannel"),
            setDragPayload,
            getDropZone,
            setDropZoneInteractable: scopedWrite("setDropZoneInteractable"),
            setDropZoneChannels: scopedWrite("setDropZoneChannels"),
            getSortingGroupEnabled: read("getSortingGroupEnabled"),
            setSortingGroupEnabled: scopedWrite("setSortingGroupEnabled"),
            getSortingGroupLayer: read("getSortingGroupLayer"),
            setSortingGroupLayer: scopedWrite("setSortingGroupLayer"),
            getSortingGroupOrder: read("getSortingGroupOrder"),
            setSortingGroupOrder: scopedWrite("setSortingGroupOrder"),
            getSortingGroupSortAtRoot: read("getSortingGroupSortAtRoot"),
            setSortingGroupSortAtRoot: scopedWrite("setSortingGroupSortAtRoot"),
            getCanvasGroupAlpha: read("getCanvasGroupAlpha"),
            setCanvasGroupAlpha: scopedWrite("setCanvasGroupAlpha"),
            getCanvasGroupInteractable: read("getCanvasGroupInteractable"),
            setCanvasGroupInteractable: scopedWrite("setCanvasGroupInteractable"),
            getCanvasGroupBlocksRaycasts: read("getCanvasGroupBlocksRaycasts"),
            setCanvasGroupBlocksRaycasts: scopedWrite("setCanvasGroupBlocksRaycasts"),
            getCanvasGroupIgnoreParentGroups: read("getCanvasGroupIgnoreParentGroups"),
            setCanvasGroupIgnoreParentGroups: scopedWrite("setCanvasGroupIgnoreParentGroups"),
            isActive: read("isActive"),
            getInput: read("getInput"),
            setPointerLock: (enabled) => call(token, "setPointerLock", entity, enabled),
            setGamepadVibration: (id, low, high, durationMs) => {
                if (!call(token, "getInput", entity).gamepads.some((pad) => pad.id === id && pad.canVibrate)) return false;
                call(token, "setGamepadVibration", entity, [id, low, high, durationMs]);
                return true;
            },
            physics2d: freeze({
                allowOneWayPassThrough: (actor, platform, durationSec = 0.2) => call(token, "allowOneWayPassThrough", actor, platform, durationSec),
                clearOneWayPassThrough: (actor) => call(token, "clearOneWayPassThrough", actor, true),
            }),
            getBodyVelocity2D: read("getBodyVelocity2D"),
            getBodyVelocity3D: read("getBodyVelocity3D"),
            getGravity2D: () => call(token, "getGravity2D"),
            getGravity3D: () => call(token, "getGravity3D"),
            setGravity2D: (gravity) => call(token, "setGravity2D", entity, gravity),
            setGravity3D: (gravity) => call(token, "setGravity3D", entity, gravity),
            addForce2D: write("addForce2D"),
            addForce3D: write("addForce3D"),
            addImpulse2D: write("addImpulse2D"),
            addImpulse3D: write("addImpulse3D"),
            getBodyMassProperties2D(...args) {
                return args.length <= 1 ? call(token, "getBodyMassProperties2D", args[0]) : null;
            },
            getContacts2D(target, options) {
                const hits = call(token, "getContacts2D", ...contactRequest(target, options));
                for (const hit of hits) {
                    freeze(hit.selfEntity);
                    freeze(hit.selfSlot);
                    freeze(hit.otherEntity);
                    freeze(hit.otherSlot);
                    freeze(hit.point);
                    freeze(hit.normal);
                    freeze(hit);
                }
                return freeze(hits);
            },
            getBodyPointVelocity2D: pointVelocity("getBodyPointVelocity2D"),
            getBodyRelativePointVelocity2D: pointVelocity("getBodyRelativePointVelocity2D"),
            raycast2D(origin, direction, maxDistance, options) {
                const hit = call(token, "raycast2D", { origin, direction, maxDistance, options });
                if (hit === null) return null;
                freeze(hit.entity);
                freeze(hit.point);
                freeze(hit.normal);
                return freeze(hit);
            },
            overlapPoint2D(point, options) {
                const hits = call(token, "overlapPoint2D", { point: coordinatePair(point), options });
                for (const hit of hits) freeze(hit);
                return freeze(hits);
            },
            boxCast2D(origin, size, angleDegrees, direction, maxDistance, options) {
                return freezeSweepHit(call(token, "boxCast2D", { origin, size, angleDegrees, direction, maxDistance, options }));
            },
            overlapCapsule2D(center, size, axis, angleDegrees, options) {
                const hits = call(token, "overlapCapsule2D", { center, size, axis, angleDegrees, options }) ?? [];
                for (const hit of hits) {
                    freeze(hit.entity);
                    freeze(hit.slot);
                    freeze(hit);
                }
                return freeze(hits);
            },
            capsuleCast2D(origin, size, axis, angleDegrees, direction, maxDistance, options) {
                return freezeSweepHit(call(token, "capsuleCast2D", { origin, size, axis, angleDegrees, direction, maxDistance, options }));
            },
            ...(nativeHost ? {
                findPath2D(tilemap, start, goal, options) {
                    const result = call(token, "findPath2D", { tilemap, start, goal, options });
                    for (const cell of result.cells) freeze(cell);
                    for (const point of result.waypoints) freeze(point);
                    freeze(result.cells);
                    freeze(result.waypoints);
                    return freeze(result);
                },
                colliderDistanceRef2D(target = entity) {
                    const reference = call(token, "colliderDistanceRef2D", target);
                    return reference === null ? null : freeze(reference);
                },
                colliderDistance2D(a, b) {
                    const result = call(token, "colliderDistance2D", a, b);
                    freeze(result.pointA);
                    freeze(result.pointB);
                    freeze(result.normal);
                    return freeze(result);
                },

            } : {}),
            findPath3D(start, goal, options) {
                const result = call(token, "findPath3D", start, goal, options);
                for (const point of result.waypoints) freeze(point);
                freeze(result.waypoints);
                if (result.linkSpans !== undefined) {
                    for (const span of result.linkSpans) freeze(span);
                    freeze(result.linkSpans);
                }
                return freeze(result);
            },
            getAgentStatus(target = entity) {
                const result = call(token, "getAgentStatus", target);
                if (result === null) return null;
                freeze(result.velocity);
                if (result.destination !== null) freeze(result.destination);
                freeze(result.avoidance);
                return freeze(result);
            },
            setDestination(...args) {
                const scoped = entity !== undefined && (args.length === 1 || Array.isArray(args[0]));
                const [target, goal, options] = scoped ? [entity, ...args] : args;
                call(token, "setDestination", target, goal, options);
            },
            setNavObstacleCarving: scopedWrite("setNavObstacleCarving"),
            setAgentAvoidance: scopedWrite("setAgentAvoidance"),
            ...(nativeNavigation ? {
                getAgentAreaMask: read("getAgentAreaMask"),
                setAgentAreaMask: scopedWrite("setAgentAreaMask"),
                getAgentAreaCost(...args) {
                    const [target, area] = entity !== undefined && args.length === 1 ? [entity, ...args] : args;
                    return call(token, "getAgentAreaCost", target, area);
                },
                setAgentAreaCost(...args) {
                    const [target, area, cost] = entity !== undefined && args.length === 2 ? [entity, ...args] : args;
                    call(token, "setAgentAreaCost", target, area, cost);
                },
            } : {}),
            stopAgent: (target = entity) => call(token, "stopAgent", target),
            getCollisionMask3D: read("getCollisionMask3D"),
            setSpotLight: write("setSpotLight"),
            setCollisionMask3D: write("setCollisionMask3D"),
            raycast3D(origin, direction, maxDistance, options) {
                const hit = call(token, "raycast3D", { origin, direction, maxDistance, options });
                if (hit === null) return null;
                freeze(hit.entity);
                freeze(hit.point);
                freeze(hit.normal);
                return freeze(hit);
            },
            shapeCast3D(shape, origin, rotation, direction, maxDistance, options) {
                const hit = call(token, "shapeCast3D", { shape, origin, rotation, direction, maxDistance, options });
                if (hit === null) return null;
                freeze(hit.entity);
                freeze(hit.center);
                freeze(hit.point);
                freeze(hit.normal);
                return freeze(hit);
            },
            overlapShape3D(shape, origin, rotation, options) {
                const hits = call(token, "overlapShape3D", { shape, origin, rotation, options });
                for (const hit of hits) {
                    freeze(hit.entity);
                    freeze(hit);
                }
                return freeze(hits);
            },
            hasCharacterController3D: read("hasCharacterController3D"),
            hasNativeComponent: (target, kind) => call(token, "hasNativeComponent", target, kind),
            moveCharacter3D: write("moveCharacter3D"),
            enableRagdoll: (target = entity) => call(token, "enableRagdoll", target, true),
            disableRagdoll(...args) {
                const scoped = entity !== undefined && (args.length === 0 || args[0] === null || typeof args[0] === "number");
                const [target, blendDuration] = scoped ? [entity, args[0]] : [args[0] ?? entity, args[1]];
                call(token, "disableRagdoll", target, blendDuration === undefined ? null : blendDuration);
            },
            applyRagdollImpulse(...args) {
                const scoped = entity !== undefined && (typeof args[0] === "string" || typeof args[0] === "number");
                const [target, bone, impulse, worldPoint] = scoped ? [entity, ...args] : args;
                call(token, "applyRagdollImpulse", target, { bone, impulse, worldPoint: worldPoint ?? null });
            },
            getCharacterMovement3D(target = entity) {
                const result = call(token, "getCharacterMovement3D", target);
                if (result === null) return null;
                freeze(result.translation);
                return freeze(result);
            },
            ...(() => {
                const jointWrites = {};
                if (nativeHost) {
                    for (const name of [
                        "setFixedJoint2DEnabled", "setFixedJoint2DConnectedBody", "setFixedJoint2DCollideConnected",
                        "setHingeJoint2DEnabled", "setHingeJoint2DConnectedBody", "setHingeJoint2DCollideConnected", "setHingeJoint2DLimits", "setHingeJoint2DMotor",
                        "setDistanceJoint2DEnabled", "setDistanceJoint2DConnectedBody", "setDistanceJoint2DCollideConnected", "setDistanceJoint2DSettings",
                        "setSpringJoint2DEnabled", "setSpringJoint2DConnectedBody", "setSpringJoint2DCollideConnected", "setSpringJoint2DSettings",
                        "setPrismaticJoint2DEnabled", "setPrismaticJoint2DConnectedBody", "setPrismaticJoint2DCollideConnected", "setPrismaticJoint2DLimits", "setPrismaticJoint2DMotor",
                        "setFixedJoint3DEnabled", "setFixedJoint3DConnectedBody", "setFixedJoint3DCollideConnected",
                        "setHingeJoint3DEnabled", "setHingeJoint3DConnectedBody", "setHingeJoint3DCollideConnected", "setHingeJoint3DLimits", "setHingeJoint3DMotor",
                        "setDistanceJoint3DEnabled", "setDistanceJoint3DConnectedBody", "setDistanceJoint3DCollideConnected", "setDistanceJoint3DSettings",
                        "setSpringJoint3DEnabled", "setSpringJoint3DConnectedBody", "setSpringJoint3DCollideConnected", "setSpringJoint3DSettings",
                        "setPrismaticJoint3DEnabled", "setPrismaticJoint3DConnectedBody", "setPrismaticJoint3DCollideConnected", "setPrismaticJoint3DLimits", "setPrismaticJoint3DMotor",
                        "setConfigurableJoint3DEnabled", "setConfigurableJoint3DConnectedBody", "setConfigurableJoint3DCollideConnected",
                        "setConfigurableJoint3DMotion", "setConfigurableJoint3DLimits", "setConfigurableJoint3DDrive", "setConfigurableJoint3DTarget", "setConfigurableJoint3DBreak",
                    ]) jointWrites[name] = write(name);
                }
                return jointWrites;
            })(),
            getFixedJoint2D: jointRead("getFixedJoint2D"),
            getHingeJoint2D: jointRead("getHingeJoint2D"),
            getDistanceJoint2D: jointRead("getDistanceJoint2D"),
            getSpringJoint2D: jointRead("getSpringJoint2D"),
            getPrismaticJoint2D: jointRead("getPrismaticJoint2D"),
            getFixedJoint3D: jointRead("getFixedJoint3D"),
            getHingeJoint3D: jointRead("getHingeJoint3D"),
            getDistanceJoint3D: jointRead("getDistanceJoint3D"),
            getSpringJoint3D: jointRead("getSpringJoint3D"),
            getPrismaticJoint3D: jointRead("getPrismaticJoint3D"),
            getConfigurableJoint3D: jointRead("getConfigurableJoint3D"),
            setFixedJointEnabled: write("setFixedJointEnabled"),
            setFixedJointConnectedBody: write("setFixedJointConnectedBody"),
            setHingeJointEnabled: write("setHingeJointEnabled"),
            setHingeJointLimits: write("setHingeJointLimits"),
            setHingeJointMotor: write("setHingeJointMotor"),
            isGrounded2D: read("isGrounded2D"),
            getCanvasSize: read("getCanvasSize"),
            setBodyVelocity2D: write("setBodyVelocity2D"),
            setBodyVelocity3D: write("setBodyVelocity3D"),
            setBodyFrozen2D: write("setBodyFrozen2D"),
            setAnimatorFloat: (target, name, value) => call(token, "setAnimatorFloat", target, { name, value }),
            setAnimatorInt: (target, name, value) => call(token, "setAnimatorInt", target, { name, value }),
            setAnimatorBool: (target, name, value) => call(token, "setAnimatorBool", target, { name, value }),
            fireAnimatorTrigger: (target, name) => call(token, "setAnimatorTrigger", target, { name, value: true }),
            resetAnimatorTrigger: (target, name) => call(token, "setAnimatorTrigger", target, { name, value: false }),
            setAnimatorOverrideWeight: write("setAnimatorOverrideWeight"),
            setAnimatorLayerWeight3D: (target, layerIndex, weight) => call(token, "setAnimatorLayerWeight3D", target, { layerIndex, weight }),
            setLayerWeight: (target, layerIndex, weight) => call(token, "setLayerWeight", target, { layerIndex, weight }),
            setAimConstraint3D: write("setAimConstraint3D"),
            getAnimatorState3D(target = entity) {
                const state = call(token, "getAnimatorState3D", target);
                if (state === null) return null;
                freeze(state.subStatePath);
                return freeze(state);
            },
            setFootIkWeight3D: write("setFootIkWeight3D"),
            setRigConstraintWeight3D(...args) {
                const scoped = args.length === 2;
                const [target, index, weight] = scoped ? [entity, ...args] : args;
                call(token, "setRigConstraintWeight3D", target, { index, weight });
            },
            setAnimationPaused: write("setAnimationPaused"),
            replayAnimation: (target = entity) => call(token, "replayAnimation", target, true),
            replayAnimationTracked: (target = entity) => call(token, "replayAnimationTracked", target, true),
            playTimeline: (target = entity) => call(token, "playTimeline", target, true),
            stopTimeline: (target = entity) => call(token, "stopTimeline", target, true),
            setTimelineTime: write("setTimelineTime"),
            sampleTerrainHeight: (target, worldX, worldZ) => call(token, "sampleTerrainHeight", target, worldX, worldZ),
            sampleTerrainNormal: (target, worldX, worldZ) => call(token, "sampleTerrainNormal", target, worldX, worldZ),
            setBlackboardValue: (target, key, value) => call(token, "setBlackboardValue", target, key, value),
            getBlackboardValue: (target, key) => call(token, "getBlackboardValue", target, key),
            getPerceivedTarget: (target = entity) => call(token, "getPerceivedTarget", target),
            emitAiNoise: (position, radius, loudness, teamId = 0) => call(token, "emitAiNoise", position, [radius, loudness, teamId]),
            drainBehaviorActions: (target = entity) => call(token, "drainBehaviorActions", target),
            setVehicleInput: (target, input) => call(token, "setVehicleInput", target, input),
            getVehicleTelemetry: (target = entity) => call(token, "getVehicleTelemetry", target),
            setClothWind: (target, wind, turbulence) => call(token, "setClothWind", target, wind, turbulence),
            addSoftBodyImpulse: (target, impulse) => call(token, "addSoftBodyImpulse", target, impulse),
            netHost: (port) => call(token, "netHost", port),
            netConnect: (addr) => call(token, "netConnect", addr),
            netDisconnect: () => call(token, "netDisconnect"),
            netGetStatus: () => call(token, "netGetStatus"),
            netSendRpc: (target, method, payload, rpcTarget = "server") => call(token, "netSendRpc", target, method, [payload, rpcTarget]),
            netDrainRpcs: (target) => call(token, "netDrainRpcs", target),
            netSetProp: (target, key, value) => call(token, "netSetProp", target, key, value),
            netGetProp: (target, key) => call(token, "netGetProp", target, key),
            netSubmitInput: (moveVec3, lookYaw, buttons) => call(token, "netSubmitInput", moveVec3, lookYaw, buttons),
            dlcListMounted: () => call(token, "dlcListMounted"),
            dlcMountPak: (id, relPath, expectedBlake3, priority = 1) => call(token, "dlcMountPak", id, relPath, [expectedBlake3, priority]),
            dlcUnmount: (id) => call(token, "dlcUnmount", id),
            dlcReadText: (virtualPath) => call(token, "dlcReadText", virtualPath),
            playParticles3D: (target = entity) => call(token, "playParticles3D", target),
            stopParticles3D: (target = entity) => call(token, "stopParticles3D", target),
            setLightIntensity2D: write("setLightIntensity2D"),
            setLightOuterRadius2D: write("setLightOuterRadius2D"),
            setLightShadows2D: write("setLightShadows2D"),
            setLightSpotAngles2D: (target, innerAngleDeg, outerAngleDeg) => call(token, "setLightSpotAngles2D", target, { innerAngleDeg, outerAngleDeg }),
            setLightShadowSoftness2D: write("setLightShadowSoftness2D"),
            setLightHeight2D: write("setLightHeight2D"),
            requestReflectionProbeRender: (target = entity) => call(token, "requestReflectionProbeRender", target, true),
            setButtonInteractable: write("setButtonInteractable"),
            setMeshRendererEnabled: write("setMeshRendererEnabled"),
            setMaterialBaseColor: (target, r, g, b, a) => call(token, "setMaterialBaseColor", target, [r, g, b, a]),
            setMaterialMetallic: (target, value) => call(token, "setMaterialMetallic", target, value),
            setMaterialRoughness: (target, value) => call(token, "setMaterialRoughness", target, value),
            setMaterialEmissive: (target, r, g, b, intensity) => call(token, "setMaterialEmissive", target, { color: [r, g, b], intensity }),
            setMaterialAlphaCutoff: (target, value) => call(token, "setMaterialAlphaCutoff", target, value),
            setMaterialUvTransform: (target, tileX, tileY, offX, offY) => call(token, "setMaterialUvTransform", target, { tiling: [tileX, tileY], offset: [offX, offY] }),
            setMaterialFloat: (target, nameOrId, value) => call(token, "setMaterialFloat", target, { id: encodePropertyId(nameOrId), value }),
            setMaterialColor: (target, nameOrId, r, g, b, a) => call(token, "setMaterialColor", target, { id: encodePropertyId(nameOrId), value: [r, g, b, a] }),
            setMaterialVec4: (target, nameOrId, x, y, z, w) => call(token, "setMaterialVec4", target, { id: encodePropertyId(nameOrId), value: [x, y, z, w] }),
            clearMaterialPropertyBlock: (target = entity) => call(token, "clearMaterialPropertyBlock", target, true),
            Shader,
            Material: freeze({
                setBaseColor: (target, r, g, b, a) => call(token, "setMaterialBaseColor", target, [r, g, b, a]),
                getBaseColor: frozenRead("getMaterialBaseColor"),
                setMetallic: (target, value) => call(token, "setMaterialMetallic", target, value),
                setRoughness: (target, value) => call(token, "setMaterialRoughness", target, value),
                setEmissive: (target, r, g, b, intensity) => call(token, "setMaterialEmissive", target, { color: [r, g, b], intensity }),
                setAlphaCutoff: (target, value) => call(token, "setMaterialAlphaCutoff", target, value),
                setUvTransform: (target, tileX, tileY, offX, offY) => call(token, "setMaterialUvTransform", target, { tiling: [tileX, tileY], offset: [offX, offY] }),
                setFloat: (target, nameOrId, value) => call(token, "setMaterialFloat", target, { id: encodePropertyId(nameOrId), value }),
                setColor: (target, nameOrId, r, g, b, a) => call(token, "setMaterialColor", target, { id: encodePropertyId(nameOrId), value: [r, g, b, a] }),
                setVec4: (target, nameOrId, x, y, z, w) => call(token, "setMaterialVec4", target, { id: encodePropertyId(nameOrId), value: [x, y, z, w] }),
                clearPropertyBlock: (target = entity) => call(token, "clearMaterialPropertyBlock", target, true),
            }),
            setTextColor: write("setTextColor"),
            setImageColor: write("setImageColor"),
            ...(nativeHost ? { setImageSprite: scopedWrite("setImageSprite") } : {}),
            setGridColumns: write("setGridColumns"),
            setGridSpacing: write("setGridSpacing"),
            setCanvasInputEnabled: write("setCanvasInputEnabled"),
            setCanvasModal: write("setCanvasModal"),
            setCanvasFocus: write("setCanvasFocus"),
            consumeCanvasInput: () => call(token, "consumeCanvasInput", entity, true),
            setPosition: write("setPosition"),
            setTransform: write("setTransform"),
            setText: write("setText"),
            setSpriteOrder: write("setSpriteOrder"),
            setSpriteColor: write("setSpriteColor"),
            setActive: write("setActive"),
            setSliderValue: controlWrite("setSliderValue"),
            setToggleOn: controlWrite("setToggleOn"),
            setDropdownValue: controlWrite("setDropdownValue"),
            setDropdownOptions: controlWrite("setDropdownOptions"),
            ...(nativeHost ? {
                setVirtualListItems: controlWrite("virtualList.setVirtualListItems"),
                insertVirtualListItem: controlWrite("virtualList.insertVirtualListItem"),
                updateVirtualListItem: controlWrite("virtualList.updateVirtualListItem"),
                removeVirtualListItem: controlWrite("virtualList.removeVirtualListItem"),
                moveVirtualListItem: controlWrite("virtualList.moveVirtualListItem"),
                clearVirtualListItems: controlWrite("virtualList.clearVirtualListItems"),
                scrollVirtualListToOffset: controlWrite("virtualList.scrollVirtualListToOffset"),
                scrollVirtualListToIndex: controlWrite("virtualList.scrollVirtualListToIndex"),
                scrollVirtualListToKey: controlWrite("virtualList.scrollVirtualListToKey"),
                getVirtualListCount: read("virtualList.getVirtualListCount"),
                getVirtualRowIdentity(target = entity) {
                    const row = call(token, "virtualList.getVirtualRowIdentity", target);
                    if (row === null) return null;
                    freeze(row.listEntity);
                    freeze(row.rowEntity);
                    return freeze(row);
                },
                findRowChild: controlWrite("virtualList.findRowChild"),
            } : {}),
            log: freeze({
                info: (message) => call(token, "info", message),
                warn: (message) => call(token, "warn", message),
                error: (message) => call(token, "error", message),
            }),
            ...extras,
        };
    };
    return freeze({
        global: freeze({ ...methods(0, undefined), emitParticles2D: (target, count) => call(0, "emitParticles2D", target, count),
            getParticleState2D: (target) => call(0, "getParticleState2D", target) }),
        context(token, entity, slotId, time) {
            const gizmoLine = (from, to, color = [1, 1, 1, 1]) => call(token, "setGizmoLine", entity, { from, to, color });
            // Add the per-call fields to the method table without copying the entire host API.
            return freeze(methods(token, freeze(entity), {
                entity, slotId, time: freeze(time),
                gizmos: freeze({
                    line: gizmoLine,
                    rect2D: (min, max, color = [1, 1, 1, 1]) => {
                        const points = [min, [max[0], min[1], min[2]], [max[0], max[1], min[2]], [min[0], max[1], min[2]]];
                        for (let i = 0; i < 4; ++i) gizmoLine(points[i], points[(i + 1) % 4], color);
                    },
                    circle2D: (center, radius, color = [1, 1, 1, 1]) => {
                        if (!Number.isFinite(radius) || radius <= 0) throw RangeError("Gizmo circle radius must be finite and positive");
                        const point = (i) => {
                            const angle = i * Math.PI / 12;
                            return [center[0] + Math.cos(angle) * radius, center[1] + Math.sin(angle) * radius, center[2]];
                        };
                        let from = point(0);
                        for (let i = 1; i <= 24; ++i) {
                            const to = point(i % 24);
                            gizmoLine(from, to, color);
                            from = to;
                        }
                    },
                }),
                assets: freeze({
                    readJson: assetReader(token, "readJson"),
                    readText: assetReader(token, "readText"),
                    preload: (references, options) => createAsyncHandle(token, "preload", options, cb => call(token, "asyncLoad.preload", references, cb)),
                }),
                sendEvent: (target, slot, name, data) => call(token, "sendEvent", target, slot, [name, encodeMessage(data)]),
                setTimer: (seconds, repeat = false, data) => call(token, "setTimer", seconds, repeat, encodeMessage(data)),
                cancelTimer: id => call(token, "cancelTimer", id),
                getSiblingIndex: (target) => call(token, "getSiblingIndex", target),
                setSiblingIndex: (target, index) => call(token, "setSiblingIndex", target, index),
            }));
        },
        parseMessage: JSON.parse,
        ignorePromise(promise) { void promise.catch(() => {}); },
        freeze,
        hasOwn,
    });
})
