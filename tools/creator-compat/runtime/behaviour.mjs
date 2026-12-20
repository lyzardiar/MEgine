import { createClock } from './clock.mjs';
import { createNodes } from './nodes.mjs';
import { createTweens } from './tween.mjs';
import { createSystem } from './system.mjs';

// The compiler embeds this function and its dependencies unchanged.
// Only enter project modules during a lifecycle callback, never during schema
// extraction. Each component has its own module cache and owns its async work.
export function createBehaviour(spec, makeModules) {
  const states = new WeakMap();
  // Host adapters may reject an inconsistent, otherwise valid module
  // snapshot. Only a failure during import can request a fresh module graph.
  class RetryableImportError extends Error {}
  const retryable = new WeakSet();
  const fields = Object.create(null);
  for (const { name } of spec.bindings) fields[name] = { type: 'entity' };
  const scenes = new Set(spec.sceneBindings);
  for (const name of scenes) fields[name] = { type: 'string', default: '' };

  // All buttons reference the same script asset as their actual component.
  // Relay instances have no app module graph or lifecycle of their own.
  const receivers = new Map();
  const direct = spec.handlers ?? [];
  const mountedHandlers = spec.mountedHandlers ?? [];
  const dynamicHandlers = spec.dynamicHandlers ?? [];
  if (dynamicHandlers.length) fields.creatorButton = { type: 'entity' };
  const handlers = new Set([...direct, ...mountedHandlers.flatMap(child => child.handlers)]);
  if (handlers.size) {
    fields.creatorReceiver = { type: 'entity' };
    fields.creatorHandler = { type: 'string', default: '' };
    fields.creatorData = { type: 'string', default: '' };
  }
  function key(entity) {
    if (!Number.isInteger(entity?.lo) || !Number.isInteger(entity?.hi)) return null;
    return entity.lo + ':' + entity.hi;
  }
  function relay(receiver) {
    return (ctx, event, count) => {
      if (event !== 'click') return;
      const runtime = dynamicHandlers.length && receiver.creatorButton;
      const method = runtime ? null : receiver.creatorHandler;
      if (runtime) {
        if (!key(ctx.entity) || key(ctx.entity) !== key(runtime) || receiver.creatorHandler) {
          throw new Error('Invalid native button receiver');
        }
      } else if (!handlers.has(method)) throw new Error('Unbound button handler ' + method);
      const route = receivers.get(runtime ? key(runtime) + ':@' : key(receiver.creatorReceiver) + ':' + method);
      if (!route?.endpoint.active) return;
      const { endpoint, instance } = route;
      if (endpoint.pending.length >= 128) throw new Error('Too many pending clicks on ' + spec.className);
      endpoint.pending.push({ source: ctx.entity, method, instance, data: receiver.creatorData ?? '', count });
    };
  }

  function createInstance(receiver) {
    const endpoint = { active: false, pending: [] };
    const addresses = [];
    let ready = false;
    // The serialized target owns the method. The parent remains the only
    // native script ticking this graph, including its mounted cc.Components.
    function register(instance, methods) {
      const id = key(instance.node?.entity);
      if (!id) throw new Error('Missing button receiver');
      const keys = methods.map(method => {
        if (typeof instance[method] !== 'function') throw new Error('Missing button handler ' + method);
        const address = id + ':' + method;
        if (receivers.has(address)) throw new Error('Ambiguous button receiver for ' + method);
        return address;
      });
      for (const address of keys) {
        addresses.push(address);
        receivers.set(address, { endpoint, instance });
      }
    }
    function registerMounted(instance) {
      if (instance instanceof Button && dynamicHandlers.length) {
        const address = key(instance.node.entity) + ':@';
        if (receivers.has(address)) throw new Error('Ambiguous native button');
        addresses.push(address);
        receivers.set(address, { endpoint, instance });
      }
      for (const { className, handlers } of mountedHandlers) {
        if (classes.get(className) === instance.constructor) register(instance, handlers);
      }
    }
    function disconnect() {
      for (const address of addresses) {
        if (receivers.get(address)?.endpoint === endpoint) receivers.delete(address);
      }
      addresses.length = 0;
      endpoint.pending.length = 0;
    }
    let current = null;
    function host() {
      if (!current) throw new Error('Component outside MEngine callback');
      return current;
    }
    const clock = createClock(error => { throw error instanceof Error ? error : new Error(String(error)); });
    const classes = new Map(), scriptTypes = new WeakSet();
    const nodes = createNodes(host, clock, { classes, attach: attachScript });
    const motions = createTweens();
    const cc = nodes.cc;
    // Rebound buttons send clicks to the graph that mounted this native node.
    // Only public callbacks selected from the TypeScript source are callable.
    const dynamic = new Map(dynamicHandlers.map(row => [row.className, new Set(row.handlers)]));
    class EventHandler {
      constructor() {
        this.target = null;
        this.component = this.handler = this.customEventData = '';
      }
      emit(args) {
        if (!dynamic.get(this.component)?.has(this.handler)) {
          throw new Error('Unbound runtime button method ' + this.component + '.' + this.handler);
        }
        const klass = classes.get(this.component);
        if (!(this.target instanceof cc.Node) || !this.target.isValid || !this.target.activeInHierarchy) return;
        const owner = klass && this.target.getComponent(klass);
        if (!owner?.isValid || owner.enabled === false) return;
        const params = this.customEventData == null || this.customEventData === ''
          ? args : [...args, this.customEventData];
        owner[this.handler](...params);
      }
      static emitEvents(events, ...args) {
        if (!Array.isArray(events) || events.length > 128) throw new Error('Invalid runtime button event list');
        for (const event of events.slice()) {
          if (!(event instanceof EventHandler)) throw new TypeError('Expected a cc.EventHandler');
          event.emit(args);
        }
      }
    }
    class Button extends cc.Component {
      constructor() {
        super();
        this.enabled = this.interactable = true;
        this.clickEvents = [];
      }
    }
    Button.EventType = Object.freeze({ CLICK: 'click' });
    cc.Button = Button;
    cc.EventHandler = cc.Component.EventHandler = EventHandler;
    const disallowMultiple = new WeakSet([Button]);
    const mounted = [];
    const frames = new Map();
    const console = {};
    for (const level of ['log', 'info', 'warn', 'error', 'debug']) {
      console[level] = (...values) => host().log[level === 'log' || level === 'debug' ? 'info' : level](
        '[' + spec.className + '] ' + values.map(value => String(value)).join(' '));
    }
    // Console timers use the same per-instance simulation time as performance.now().
    // They can span callbacks, so only keep the timestamp and borrow the current logger.
    const timers = new Map();
    console.time = (label = 'default') => {
      const key = String(label);
      if (timers.has(key)) return console.warn('Timer already exists: ' + key);
      timers.set(key, clock.performance.now());
    };
    function reportTime(label, end, values) {
      const key = String(label);
      if (!timers.has(key)) return console.warn('Unknown timer: ' + key);
      const elapsed = clock.performance.now() - timers.get(key);
      if (end) timers.delete(key);
      console.log(key + ': ' + elapsed.toFixed(3) + ' ms', ...values);
    }
    console.timeLog = (label = 'default', ...values) => reportTime(label, false, values);
    console.timeEnd = (label = 'default') => reportTime(label, true, []);
    // Field metadata was checked against the prefab during import. Legacy TS
    // decorators must leave descriptors and constructors intact at runtime.
    cc._decorator = {
      ccclass(name) {
        function register(ctor) {
          const className = typeof name === 'string' && name ? name : ctor.name;
          if (classes.has(className) && classes.get(className) !== ctor &&
              (dynamic.has(className) || mountedHandlers.some(child => child.className === className))) {
            throw new Error('Ambiguous mounted class ' + className);
          }
          classes.set(className, ctor);
          scriptTypes.add(ctor);
          return ctor;
        }
        return typeof name === 'function' ? register(name) : register;
      },
      property(_type, key) { if (key === undefined) return () => {}; },
      menu() { return ctor => ctor; },
      disallowMultiple(value = true) {
        function mark(ctor) { if (value) disallowMultiple.add(ctor); return ctor; }
        return typeof value === 'function' ? mark(value) : mark;
      },
    };
    cc.tween = motions.tween;
    cc.Tween = motions.Tween;
    const atlases = new Map();
    function frameAt(path) {
      if (!frames.has(path)) {
        const frame = new cc.SpriteFrame(spec.resources[path]);
        frame.name = spec.frameNames?.[path] ?? path.slice(path.lastIndexOf('/') + 1);
        frames.set(path, frame);
      }
      return frames.get(path);
    }
    // Serialized references are available before onLoad. Resolve the complete
    // list before publishing any frames into resources.get()'s cache.
    function spriteFrames(paths) {
      if (!Array.isArray(paths) || paths.length > 4096) throw new TypeError('Expected a SpriteFrame array');
      for (const path of paths) {
        if (path !== null && (typeof path !== 'string' || !Object.hasOwn(spec.resources ?? {}, path))) {
          throw new Error('No imported SpriteFrame for ' + String(path));
        }
      }
      return paths.map(path => path === null ? null : frameAt(path));
    }
    cc.SpriteAtlas = class SpriteAtlas extends cc.Asset {
      constructor(path) {
        super();
        this.name = path.slice(path.lastIndexOf('/') + 1);
        this.frames = new Map(spec.atlases[path].map(name => [name, frameAt(path + '/' + name)]));
      }
      getSpriteFrame(name) { return this.frames.get(name) ?? null; }
      getSpriteFrames() { return Array.from(this.frames.values()); }
    };
    // Explicit resource references are separate from the instance's lookup
    // cache. SpriteAtlas, SpriteFrame and SkeletonData share the same poses.
    const skeletons = new Map();
    class SkeletonData extends cc.Asset {
      constructor(path) {
        super();
        this.name = path.slice(path.lastIndexOf('/') + 1);
        this.animations = new Map();
        for (const [name, clip] of Object.entries(spec.skeletons[path])) {
          const root = path + '/' + name;
          const poses = spec.atlases[root].map(id => frameAt(root + '/' + id));
          this.animations.set(name, { ...clip, poses });
        }
      }
    }
    const audioClips = new Map();
    function resourceType(path) {
      if (Object.hasOwn(spec.audioClips ?? {}, path)) return cc.AudioClip;
      if (Object.hasOwn(spec.skeletons ?? {}, path)) return SkeletonData;
      if (Object.hasOwn(spec.atlases ?? {}, path)) return cc.SpriteAtlas;
      return cc.SpriteFrame;
    }
    function resource(path, type, load) {
      if (type === cc.AudioClip) {
        const binding = Object.hasOwn(spec.audioClips ?? {}, path) && spec.audioClips[path];
        const target = binding && receiver[binding];
        let current = audioClips.get(path);
        // Failed loads have no cache entry. A later request may bind a new
        // scene entity, or the mixer may have mounted the clip in the meantime.
        if (current && (!target || target.lo !== current.lo || target.hi !== current.hi)) {
          audioClips.delete(path);
          current = null;
        }
        if (!target || (!current && !load)) return null;
        const clip = current?.clip ?? nodes.audioClip(target, path);
        if (!(clip.getDuration() > 0)) {
          audioClips.delete(path);
          return null;
        }
        if (!current) audioClips.set(path, { clip, lo: target.lo, hi: target.hi });
        return clip;
      }
      if (type === SkeletonData) {
        if (load && Object.hasOwn(spec.skeletons ?? {}, path) && !skeletons.has(path)) {
          skeletons.set(path, new SkeletonData(path));
        }
        return skeletons.get(path) ?? null;
      }
      if (type === cc.SpriteAtlas) {
        if (load && Object.hasOwn(spec.atlases ?? {}, path) && !atlases.has(path)) {
          atlases.set(path, new cc.SpriteAtlas(path));
        }
        return atlases.get(path) ?? null;
      }
      if (type !== cc.SpriteFrame || !Object.hasOwn(spec.resources ?? {}, path)) return null;
      return load ? frameAt(path) : frames.get(path) ?? null;
    }
    cc.resources = {
      get(path, type) {
        return typeof path === 'string' ? resource(path, type ?? resourceType(path), false) : null;
      },
      load(paths, type, done) {
        if (done == null) { done = type; type = null; }
        if (typeof done !== 'function') throw new TypeError('resources.load needs a callback');
        // Snapshot requests before yielding. One batch uses one clock entry
        // and one callback, even when multiple paths name the same frame.
        const batch = Array.isArray(paths);
        const requested = batch ? paths.slice() : [paths];
        clock.setTimeout(() => {
          const loaded = [];
          for (const path of requested) {
            if (typeof path !== 'string') return done(new TypeError('Expected a resource path'), null);
            const kind = type ?? resourceType(path);
            const asset = resource(path, kind, true);
            if (!asset) {
              if (kind === cc.AudioClip && Object.hasOwn(spec.audioClips ?? {}, path)) {
                return done(new Error('Unavailable native AudioClip for ' + path +
                  ' (AudioSource field ' + spec.audioClips[path] + ')'), null);
              }
              const label = kind === SkeletonData ? 'sp.SkeletonData' : kind === cc.AudioClip ? 'AudioClip'
                : kind === cc.SpriteAtlas ? 'SpriteAtlas' : 'SpriteFrame';
              return done(new Error('No imported ' + label + ' for ' + path), null);
            }
            loaded.push(asset);
          }
          done(null, batch ? loaded : loaded[0]);
        }, 0);
      },
    };
    // Once clips finish when the native Timeline samples its last pose.
    // Keep a ticket for the specific replay, even across a long frame or pause.
    const tracks = new Map();
    function completedTracks() {
      if (!tracks.size) return;
      for (const [skeleton, { entry, ticket }] of [...tracks]) {
        if (skeleton.track !== entry) continue;
        const run = host().getNodeInfo(skeleton.node.entity)?.animation;
        if (run?.run !== ticket) {
          // An external stop, a different driver or another replay superseded it.
          tracks.delete(skeleton);
        } else if (run.finished) {
          tracks.delete(skeleton);
          skeleton.listener?.(entry);
        }
      }
    }
    // Imported sheets use one track per UiImage. New/replaced tracks start at
    // the current simulation timestamp, including inside completion callbacks.
    const sheets = new Set();
    const displays = new WeakSet();
    function detachSheet(skeleton) {
      sheets.delete(skeleton);
      displays.delete(skeleton.image);
      skeleton.unscheduleAllCallbacks();
      skeleton.queue.length = 0;
      skeleton.listener = skeleton.track = skeleton.play = skeleton.data = skeleton.pose = null;
      const components = skeleton.node?._components;
      const index = components?.indexOf(skeleton);
      if (index >= 0) components.splice(index, 1);
    }
    function advanceSheets() {
      if (!sheets.size) return;
      const now = clock.performance.now();
      for (const skeleton of sheets) {
        if (!skeleton.isValid) {
          detachSheet(skeleton);
          continue;
        }
        const play = skeleton.play;
        if (!play) continue;
        const dt = (now - play.at) / 1000;
        play.at = now;
        if (!endpoint.active || !skeleton.enabled || skeleton.paused || !skeleton.image.node.activeInHierarchy) continue;
        advanceSheet(skeleton, play, dt, now);
      }
    }
    function advanceSheet(skeleton, play, dt, now) {
      // Preserve overshoot across clips. Only consume transitions already
      // queued at frame start. A listener can clear or replace the track.
      let transitions = skeleton.queue.length;
      for (;;) {
        play.time += dt;
        if (play.time < -1e-9) return;
        const { duration, ticks } = play.clip;
        const complete = play.time + 1e-9 >= duration;
        const follow = complete && transitions > 0 && skeleton.queue.length > 0;
        const remaining = Math.max(0, play.time - duration);
        if (complete) {
          // Coalesce missed loops when there is no successor.
          if (play.entry.loop && !follow) {
            play.time %= duration;
            if (play.time + 1e-9 >= duration) play.time = 0;
          } else {
            play.time = duration;
            skeleton.play = null;
          }
        }
        const index = Math.floor((Math.max(0, play.time) / duration) * ticks + 1e-9);
        skeleton.showPose(play.clip, index);
        if (!complete) return;
        skeleton.listener?.(play.entry);
        if (!follow || play.entry !== skeleton.track || skeleton.play || !skeleton.queue.length) return;
        --transitions;
        const next = skeleton.queue.shift();
        play = skeleton.play = { ...next, at: now, time: -next.delay };
        skeleton.track = play.entry;
        if (!skeleton.enabled || skeleton.paused || !skeleton.image.node.activeInHierarchy) return;
        dt = remaining;
      }
    }
    class Skeleton extends cc.Component {
      constructor(image = null) {
        super();
        this.listener = this.track = this.play = this.data = null;
        this.queue = [];
        this.image = image;
        this.enabled = true;
        this.paused = false;
        if (image) {
          if (displays.has(image)) throw new Error('Duplicate sp.Skeleton display');
          displays.add(image);
          sheets.add(this);
        }
      }
      get isValid() { return super.isValid && (!this.image || this.image.isValid); }
      get color() { return this.tintTarget().color; }
      set color(value) { this.tintTarget().color = value; }
      tintTarget() {
        const target = this.image ?? this.node?.getComponent(cc.Sprite);
        if (!this.isValid || !target?.isValid) throw new Error('Skeleton tint requires a live UiImage');
        return target;
      }
      get skeletonData() { return this.data; }
      set skeletonData(value) {
        if (!this.image || !this.isValid) throw new Error('Expected a live dynamic sp.Skeleton');
        if (value !== null && !(value instanceof SkeletonData)) throw new TypeError('Expected sp.SkeletonData or null');
        if (value === this.data) return;
        this.clearTracks();
        this.data = value;
        if (this.pose && this.image.spriteFrame === this.pose) this.image.spriteFrame = null;
        this.pose = null;
      }
      setSkin(name) {
        if (name !== 'default') throw new Error('Only the baked default Spine skin is available');
      }
      showPose(clip, index) {
        const pose = clip.poses[Math.min(index, clip.poses.length - 1)];
        if (this.image.spriteFrame !== pose) this.image.spriteFrame = pose;
        this.pose = pose;
      }
      sheetRequest(trackIndex, name, loop, delay) {
        if (!this.image || !this.isValid) throw new Error('Expected a live dynamic sp.Skeleton');
        if (trackIndex !== 0) throw new Error('Dynamic sp.Skeleton supports only track 0');
        if (!this.data) throw new Error('Set skeletonData before setAnimation');
        const clip = this.data.animations.get(name);
        if (!clip) throw new Error('No imported Spine animation ' + name + ' for ' + this.data.name);
        if (loop === undefined) loop = clip.loop;
        if (typeof loop !== 'boolean') throw new TypeError('Expected a boolean Spine loop flag');
        if (!Number.isFinite(delay) || delay < 0) throw new RangeError('Expected a nonnegative Spine delay');
        const entry = { trackIndex, animation: { name, duration: clip.duration }, loop };
        return { entry, clip, delay };
      }
      beginSheet(request) {
        const { entry, clip, delay } = request;
        this.track = entry;
        this.play = { entry, clip, at: clock.performance.now(), time: -delay };
        if (!delay && endpoint.active && this.enabled && this.image.node.activeInHierarchy) this.showPose(clip, 0);
        return entry;
      }
      addAnimation(trackIndex, name, loop, delay = 0) {
        const next = this.sheetRequest(trackIndex, name, loop, delay);
        if (!this.play && !this.queue.length) return this.beginSheet(next);
        this.queue.push(next);
        return next.entry;
      }
      setAnimation(trackIndex, name, loop) {
        if (this.image) {
          const next = this.sheetRequest(trackIndex, name, loop, 0);
          this.queue.length = 0;
          return this.beginSheet(next);
        }
        const clip = this.clip;
        if (trackIndex !== 0 || !clip || name !== clip.animation || loop !== clip.loop) {
          throw new Error('Unmapped Spine track ' + trackIndex + ' ' + name);
        }
        this.unscheduleAllCallbacks();
        const entry = this.track = { trackIndex, animation: { name }, loop };
        tracks.delete(this);
        if (loop) {
          host().replayAnimation(this.node.entity);
          this.schedule(() => {
            if (entry === this.track) this.listener?.(entry);
          }, clip.seconds);
        } else {
          const ticket = host().replayAnimationTracked(this.node.entity);
          if (!ticket) throw new Error('Failed to start native animation ' + name);
          tracks.set(this, { entry, ticket });
        }
        return entry;
      }
      setCompleteListener(listener) { this.listener = listener; }
      clearTracks() { this.clearAnimation(); }
      clearAnimation() {
        if (this.image) {
          this.queue.length = 0;
          this.track = this.play = null;
          return;
        }
        this.unscheduleAllCallbacks();
        this.track = null;
        tracks.delete(this);
        host().setAnimationPaused(this.node.entity, true);
      }
      destroy() {
        if (!this.image) throw new Error('Cannot detach a native Spine binding');
        if (!sheets.has(this)) return false;
        if (this.isValid) this.skeletonData = null;
        detachSheet(this);
        return true;
      }
    }
    nodes.registerSkeleton(Skeleton);
    cc.sp = { Skeleton, SkeletonData };
    let wroteStorage = false;
    const system = createSystem(host, clock, console, () => { wroteStorage = true; });
    cc.sys = system.sys;
    const modules = makeModules({ ...clock, console, localStorage: system.localStorage, globalThis: system.globalThis });
    const cache = new Map([['@mengine/creator', { exports: { RetryableImportError } }],
      ['cc', { exports: cc }], ['cc/env', {
      exports: { EDITOR: false, PREVIEW: false, get NATIVE() { return cc.sys.isNative; },
        get WEB() { return cc.sys.isBrowser; }, DEV: false, DEBUG: false },
    }]]);
    function load(id) {
      if (cache.has(id)) return cache.get(id).exports;
      const factory = modules.factories[id];
      if (typeof factory !== 'function') throw new Error('Unbound module ' + id);
      const module = { exports: {} };
      cache.set(id, module);
      try {
        factory.call(module.exports, module, module.exports, name => {
          if (!Object.hasOwn(spec.deps[id], name)) throw new Error('Unknown import ' + name);
          return load(spec.deps[id][name]);
        });
      } catch (error) {
        cache.delete(id);
        // Preserve QuickJS frames from the original module for TS source lookup.
        if (error?.stack) throw error;
        throw new Error('Loading ' + id + ' failed: ' + String(error));
      }
      return module.exports;
    }
    // Script-created components live in this module instance. The parent
    // script can already be running when an asynchronous loader adds one.
    const added = new Map();
    let destroying = false;
    function syncAdded(child, state) {
      // Pure lifetime helpers only need destruction. Avoid walking their
      // ancestor chains every frame to dispatch nonexistent hooks.
      if (!state.tracked) return false;
      const active = endpoint.active && child.enabled !== false && child.node.activeInHierarchy;
      if (state.active !== active) {
        state.active = active;
        if (active) child.onEnable?.();
        else child.onDisable?.();
      }
      return state.active;
    }
    function attachScript(node, type) {
      const Klass = typeof type === 'string' ? classes.get(type) : type;
      if (!(Klass?.prototype instanceof cc.Component) || !scriptTypes.has(Klass)) {
        throw new Error('Unsupported addComponent: ' + (type?.name ?? type));
      }
      if (destroying || !node.isValid) throw new Error('Cannot add a component during teardown');
      if (disallowMultiple.has(Klass) && node.getComponent(Klass)) {
        throw new Error('Duplicate component ' + Klass.name + ' on ' + node.name);
      }
      const child = nodes.bindComponent(node, new Klass());
      const state = { active: false, started: false, tracked: false };
      try {
        child.onLoad?.();
        state.tracked = !!(child.onEnable || child.onDisable || child.start || child.update || child.lateUpdate);
        added.set(child, state);
        syncAdded(child, state);
      } catch (error) {
        added.delete(child);
        const index = node._components.indexOf(child);
        if (index >= 0) node._components.splice(index, 1);
        clock.unscheduleAll(child);
        throw error;
      }
      return child;
    }
    function tickAdded(dt) {
      for (const [child, state] of added) {
        if (!child.isValid) {
          added.delete(child);
          clock.unscheduleAll(child);
          if (state.active) child.onDisable?.();
          child.onDestroy?.();
          continue;
        }
        if (!syncAdded(child, state)) continue;
        if (!state.started) {
          state.started = true;
          child.start?.();
        }
        if (child.enabled !== false) child.update?.(dt);
      }
    }
    // Additional components in a prefab can share the root's module cache,
    // event subscriptions and scheduler. These are discovered by the project's
    // entry module, keeping page-specific conventions out of the adapter.
    function mount(node, Klass, properties = {}) {
      if (!(node instanceof cc.Node) || !(Klass?.prototype instanceof cc.Component)) {
        throw new Error('Expected a native node and a cc.Component class');
      }
      if (disallowMultiple.has(Klass) && node.getComponent(Klass)) {
        throw new Error('Duplicate component ' + Klass.name + ' on ' + node.name);
      }
      const instance = nodes.bindComponent(node, new Klass());
      for (const [key, value] of Object.entries(properties)) {
        if (key === 'node' || key === '__proto__' || key === 'constructor' || typeof instance[key] === 'function') {
          throw new Error('Cannot assign component field ' + key);
        }
        instance[key] = value;
      }
      mounted.push(instance);
      instance.onLoad?.();
      if (ready) registerMounted(instance);
      return instance;
    }
    // A sampled rig can keep its component on the original transform while
    // an imported descendant UiImage displays the atlas frames.
    function mountSkeleton(owner, display) {
      if (!(owner instanceof cc.Node) || !(display instanceof cc.Node) || !owner.isValid || !display.isValid) {
        throw new TypeError('Expected live skeleton and display nodes');
      }
      if (owner === display) return owner.addComponent(Skeleton);
      const path = new Set();
      for (let node = display; node !== owner; node = node.parent) {
        if (!node || path.has(node)) throw new Error('Skeleton display must be a descendant');
        path.add(node);
      }
      if (owner.getComponent(Skeleton) || display.getComponent(Skeleton)) {
        throw new Error('Duplicate sp.Skeleton on the owner or display');
      }
      const image = display.getComponent(cc.Sprite);
      if (!image) throw new Error('Skeleton display requires an imported UiImage');
      return nodes.bindComponent(owner, new Skeleton(image));
    }
    function loadScene(name) {
      if (!scenes.has(name)) throw new Error('Unknown scene field ' + name);
      if (!receiver[name]) throw new Error('Missing scene reference ' + name);
      return host().scene.load(receiver[name]);
    }
    // setup may use the active context to hydrate a session before onLoad.
    // Both accessors expire when the callback returns, just like launch/frame.
    const bridge = Object.freeze({
      mount, mountSkeleton, prefabPool: nodes.prefabPool, cancelPrefab: nodes.cancelPrefab, loadScene,
      frameQueue: clock.frameQueue, runSteps: clock.runSteps, spriteFrames,
    });
    let entry, component;
    function awake() {
      try {
        entry = load(spec.entry);
      } catch (error) {
        if (!wroteStorage && error instanceof RetryableImportError) retryable.add(error);
        throw error;
      }
      modules.connect(entry.globals || {});
      const Klass = classes.get(spec.className) || entry[spec.className];
      if (!(Klass?.prototype instanceof cc.Component)) {
        throw new Error('Expected cc.Component class ' + spec.className);
      }
      component = nodes.bindComponent(nodes.nodeFor(host().entity), new Klass());
      for (const { name, type, layout } of spec.bindings) {
        const entity = receiver[name];
        const node = nodes.nodeFor(entity);
        let value;
        if (node && host().getNodeInfo(entity)) {
          if (layout) {
            const attached = Object.assign(node.addComponent(cc.Layout), layout);
            if (layout.cellSize) attached.cellSize = new cc.Size(layout.cellSize);
          }
          if (type === 'Node') value = node;
          else if (type === 'sp.Skeleton') {
            value = nodes.bindComponent(node, new Skeleton());
            value.clip = spec.clips[name];
          } else value = node.getComponent(cc[type]);
        }
        if (!value) throw new Error('Missing ' + type + ' binding ' + spec.className + '.' + name);
        component[name] = value;
      }
      entry.setup?.(component, bridge, host);
      component.onLoad?.();
      if (direct.length) register(component, direct);
      for (const { className } of [...mountedHandlers, ...dynamicHandlers]) {
        if (!mounted.some(child => child.constructor === classes.get(className))) {
          throw new Error('Missing mounted button receiver ' + className + ' during setup');
        }
      }
      for (const child of mounted) registerMounted(child);
      ready = true;
    }
    function invoke(ctx, event, arg) {
      if (current) throw new Error('Reentrant component callback');
      current = ctx;
      try {
        nodes.beginFrame();
        if (event === 'awake') awake();
        else if (component) {
          switch (event) {
            case 'enable':
              endpoint.active = true;
              for (const [child, state] of added) syncAdded(child, state);
              for (const child of mounted) child.onEnable?.();
              component.onEnable?.();
              break;
            case 'start':
              component.start?.();
              for (const child of mounted) child.start?.();
              entry.launch?.(component, host, bridge);
              break;
            case 'update': {
              if (Object.keys(spec.shortcuts).length) {
                for (const key of ctx.getInput().keysPressed) {
                  if (Object.hasOwn(spec.shortcuts, key) && receiver[spec.shortcuts[key]]) {
                    loadScene(spec.shortcuts[key]);
                    return;
                  }
                }
              }
              // Use the owner's current callback, never the button's borrowed
              // ScriptContext. Re-resolve the source in case it was destroyed.
              if (endpoint.pending.length) {
                for (const { method, instance, source, data, count } of endpoint.pending.splice(0)) {
                  if (!host().getNodeInfo(source)) continue;
                  if (instance !== component && (!instance.isValid || instance.enabled === false ||
                      !instance.node.activeInHierarchy)) continue;
                  if (method === null) {
                    if (instance.interactable) {
                      EventHandler.emitEvents(instance.clickEvents, instance);
                      instance.node.emit(Button.EventType.CLICK, instance);
                    }
                    continue;
                  }
                  const target = nodes.nodeFor(source);
                  instance[method]({ target, currentTarget: target, type: 'click', count }, data);
                }
              }
              completedTracks();
              clock.tick(arg);
              advanceSheets();
              entry.frame?.(component, arg, host);
              component.update?.(arg);
              for (const child of mounted) child.update?.(arg);
              tickAdded(arg);
              motions.tick(arg);
              clock.startQueued();
              clock.flush();
              component.lateUpdate?.(arg);
              for (const child of mounted) child.lateUpdate?.(arg);
              for (const [child, state] of added) {
                if (state.started && state.active && child.enabled !== false) child.lateUpdate?.(arg);
              }
              nodes.flushLayouts();
              break;
            }
            case 'click': component.onCanvasClick?.(arg); break;
            case 'disable':
              endpoint.active = false;
              endpoint.pending.length = 0;
              component.onDisable?.();
              for (const child of mounted) child.onDisable?.();
              for (const [child, state] of added) syncAdded(child, state);
              break;
            case 'destroy':
              destroying = true;
              endpoint.active = false;
              component.onDestroy?.();
              for (const child of mounted) child.onDestroy?.();
              for (const [child, state] of added) {
                syncAdded(child, state);
                child.onDestroy?.();
              }
              break;
          }
        }
        clock.flush();
      } catch (error) {
        // Faulted native slots may never receive onDestroy. Clear only this
        // owner's routes before propagating the original script exception.
        endpoint.active = false;
        disconnect();
        throw error;
      } finally {
        current = null;
        if (event === 'destroy') {
          disconnect();
          for (const skeleton of sheets) detachSheet(skeleton);
          added.clear();
          nodes.dispose(ctx.audio);
          motions.dispose();
          clock.dispose();
          timers.clear();
          cache.clear();
          frames.clear();
          atlases.clear();
          skeletons.clear();
          tracks.clear();
        }
      }
    }
    return invoke;
  }
  return {
    fields,
    onAwake(ctx) {
      const isRelay = (handlers.size && this.creatorHandler) || (dynamicHandlers.length && this.creatorButton);
      for (let attempt = 1; ; ++attempt) {
        const invoke = isRelay ? relay(this) : createInstance(this);
        states.set(this, invoke);
        try {
          invoke(ctx, 'awake');
          return;
        } catch (error) {
          states.delete(this);
          if (!retryable.delete(error) || attempt >= 3) throw error;
          ctx.log?.warn?.('Retrying module initialization for ' + spec.className + ': ' + error.message);
        }
      }
    },
    onEnable(ctx) { states.get(this)(ctx, 'enable'); },
    onStart(ctx) { states.get(this)(ctx, 'start'); },
    onUpdate(ctx, dt) { states.get(this)(ctx, 'update', dt); },
    onCanvasClick(ctx, count) { states.get(this)(ctx, 'click', count); },
    onDisable(ctx) { states.get(this)?.(ctx, 'disable'); },
    onDestroy(ctx) {
      const invoke = states.get(this);
      states.delete(this);
      invoke?.(ctx, 'destroy');
    },
  };
}
