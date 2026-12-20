import { createClock } from './clock.mjs';
import { createNodes } from './nodes.mjs';
import { createTweens } from './tween.mjs';

// The compiler embeds this function and its three dependencies unchanged.
// Only enter project modules during a lifecycle callback, never during schema
// extraction. Each component has its own module cache and owns its async work.
export function createBehaviour(spec, makeModules) {
  const states = new WeakMap();
  const fields = Object.create(null);
  for (const { name } of spec.bindings) fields[name] = { type: 'entity' };
  const scenes = new Set(spec.sceneBindings);
  for (const name of scenes) fields[name] = { type: 'string', default: '' };

  // All buttons reference the same script asset as their actual component.
  // Relay instances have no app module graph or lifecycle of their own.
  const receivers = new Map();
  const handlers = new Set(spec.handlers);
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
      const method = receiver.creatorHandler;
      if (!handlers.has(method)) throw new Error('Unbound button handler ' + method);
      const endpoint = receivers.get(key(receiver.creatorReceiver));
      if (!endpoint?.active) return;
      if (endpoint.pending.length >= 128) throw new Error('Too many pending clicks on ' + spec.className);
      endpoint.pending.push({ source: ctx.entity, method, data: receiver.creatorData ?? '', count });
    };
  }

  function createInstance(receiver) {
    const endpoint = { active: false, pending: [] };
    let address;
    let current = null;
    function host() {
      if (!current) throw new Error('Component outside MEngine callback');
      return current;
    }
    const clock = createClock(error => { throw error instanceof Error ? error : new Error(String(error)); });
    const nodes = createNodes(host, clock);
    const motions = createTweens();
    const cc = nodes.cc;
    const classes = new Map();
    const disallowMultiple = new WeakSet();
    const mounted = [];
    const frames = new Map();
    const console = {};
    for (const level of ['log', 'info', 'warn', 'error', 'debug']) {
      console[level] = (...values) => host().log[level === 'log' || level === 'debug' ? 'info' : level](
        '[' + spec.className + '] ' + values.map(value => String(value)).join(' '));
    }
    // Field metadata was checked against the prefab during import. Legacy TS
    // decorators must leave descriptors and constructors intact at runtime.
    cc._decorator = {
      ccclass(name) {
        function register(ctor) {
          classes.set(typeof name === 'string' && name ? name : ctor.name, ctor);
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
        frame.name = path.slice(path.lastIndexOf('/') + 1);
        frames.set(path, frame);
      }
      return frames.get(path);
    }
    cc.SpriteAtlas = class SpriteAtlas {
      constructor(path) {
        this.name = path.slice(path.lastIndexOf('/') + 1);
        this.frames = new Map(spec.atlases[path].map(name => [name, frameAt(path + '/' + name)]));
      }
      getSpriteFrame(name) { return this.frames.get(name) ?? null; }
      getSpriteFrames() { return Array.from(this.frames.values()); }
    };
    cc.resources = {
      load(path, type, done) {
        if (done == null) { done = type; type = cc.SpriteFrame; }
        if (typeof done !== 'function') throw new TypeError('resources.load needs a callback');
        clock.setTimeout(() => {
          if (type === cc.SpriteAtlas) {
            if (!Object.hasOwn(spec.atlases, path)) {
              done(new Error('No imported SpriteAtlas for ' + path), null);
              return;
            }
            if (!atlases.has(path)) atlases.set(path, new cc.SpriteAtlas(path));
            done(null, atlases.get(path));
            return;
          }
          if (type !== cc.SpriteFrame || !Object.hasOwn(spec.resources, path)) {
            done(new Error('No imported SpriteFrame for ' + path), null);
            return;
          }
          done(null, frameAt(path));
        }, 0);
      },
    };
    // Once clips finish when the native Timeline samples its last pose.
    // Keep a ticket for the specific replay, even across a long frame or pause.
    const tracks = new Map();
    function completedTracks() {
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
    class Skeleton extends cc.Component {
      constructor() { super(); this.listener = null; this.track = null; }
      setAnimation(trackIndex, name, loop) {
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
      clearAnimation() {
        this.unscheduleAllCallbacks();
        this.track = null;
        tracks.delete(this);
        host().setAnimationPaused(this.node.entity, true);
      }
    }
    cc.sp = { Skeleton };
    const modules = makeModules({ ...clock, console });
    const cache = new Map([['cc', { exports: cc }], ['cc/env', {
      exports: { EDITOR: false, PREVIEW: false, NATIVE: true, WEB: false, DEV: false, DEBUG: false },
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
      return instance;
    }
    function loadScene(name) {
      if (!scenes.has(name)) throw new Error('Unknown scene field ' + name);
      if (!receiver[name]) throw new Error('Missing scene reference ' + name);
      return host().scene.load(receiver[name]);
    }
    // setup may use the active context to hydrate a session before onLoad.
    // Both accessors expire when the callback returns, just like launch/frame.
    const bridge = Object.freeze({ mount, loadScene });
    let entry, component;
    function awake() {
      entry = load(spec.entry);
      modules.connect(entry.globals || {});
      const Klass = classes.get(spec.className) || entry[spec.className];
      if (!(Klass?.prototype instanceof cc.Component)) {
        throw new Error('Expected cc.Component class ' + spec.className);
      }
      component = nodes.bindComponent(nodes.nodeFor(host().entity), new Klass());
      for (const { name, type } of spec.bindings) {
        const entity = receiver[name];
        const node = nodes.nodeFor(entity);
        let value;
        if (node && host().getNodeInfo(entity)) {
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
      for (const handler of handlers) {
        if (typeof component[handler] !== 'function') throw new Error('Missing button handler ' + handler);
      }
      component.onLoad?.();
      if (handlers.size) {
        address = key(host().entity);
        if (!address || receivers.has(address)) throw new Error('Missing or ambiguous button receiver');
        receivers.set(address, endpoint);
      }
    }
    function invoke(ctx, event, arg) {
      if (current) throw new Error('Reentrant component callback');
      current = ctx;
      nodes.beginFrame();
      try {
        if (event === 'awake') awake();
        else if (component) {
          switch (event) {
            case 'enable':
              endpoint.active = true;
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
                for (const { method, source, data, count } of endpoint.pending.splice(0)) {
                  if (!host().getNodeInfo(source)) continue;
                  const target = nodes.nodeFor(source);
                  component[method]({ target, currentTarget: target, type: 'click', count }, data);
                }
              }
              completedTracks();
              clock.tick(arg);
              entry.frame?.(component, arg, host);
              component.update?.(arg);
              for (const child of mounted) child.update?.(arg);
              motions.tick(arg);
              clock.flush();
              component.lateUpdate?.(arg);
              for (const child of mounted) child.lateUpdate?.(arg);
              break;
            }
            case 'click': component.onCanvasClick?.(arg); break;
            case 'disable':
              endpoint.active = false;
              endpoint.pending.length = 0;
              component.onDisable?.();
              for (const child of mounted) child.onDisable?.();
              break;
            case 'destroy':
              component.onDestroy?.();
              for (const child of mounted) child.onDestroy?.();
              break;
          }
        }
        clock.flush();
      } finally {
        current = null;
        if (event === 'destroy') {
          if (receivers.get(address) === endpoint) receivers.delete(address);
          endpoint.pending.length = 0;
          nodes.dispose();
          motions.dispose();
          clock.dispose();
          cache.clear();
          frames.clear();
          atlases.clear();
          tracks.clear();
        }
      }
    }
    return invoke;
  }
  return {
    fields,
    onAwake(ctx) {
      const invoke = handlers.size && this.creatorHandler ? relay(this) : createInstance(this);
      states.set(this, invoke);
      invoke(ctx, 'awake');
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
