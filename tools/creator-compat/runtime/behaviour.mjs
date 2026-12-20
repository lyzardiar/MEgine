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
  for (const name of Object.values(spec.shortcuts)) fields[name] = { type: 'string', default: '' };

  function createInstance(receiver) {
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
    };
    cc.tween = motions.tween;
    cc.Tween = motions.Tween;
    cc.resources = {
      load(path, type, done) {
        if (done == null) { done = type; type = cc.SpriteFrame; }
        if (typeof done !== 'function') throw new TypeError('resources.load needs a callback');
        clock.setTimeout(() => {
          if (type !== cc.SpriteFrame || !Object.hasOwn(spec.resources, path)) {
            done(new Error('No imported SpriteFrame for ' + path), null);
            return;
          }
          if (!frames.has(path)) frames.set(path, new cc.SpriteFrame(spec.resources[path]));
          done(null, frames.get(path));
        }, 0);
      },
    };
    class Skeleton extends cc.Component {
      constructor() { super(); this.listener = null; this.track = null; }
      setAnimation(trackIndex, name, loop) {
        const clip = this.clip;
        if (trackIndex !== 0 || !clip || name !== clip.animation || loop !== clip.loop) {
          throw new Error('Unmapped Spine track ' + trackIndex + ' ' + name);
        }
        this.unscheduleAllCallbacks();
        const entry = this.track = { trackIndex, animation: { name }, loop };
        host().setAnimationPaused(this.node.entity, false);
        host().replayAnimation(this.node.entity);
        this.schedule(() => {
          if (entry === this.track && this.listener) this.listener(entry);
        }, clip.seconds, loop ? Infinity : 0);
        return entry;
      }
      setCompleteListener(listener) { this.listener = listener; }
      clearAnimation() {
        this.unscheduleAllCallbacks();
        this.track = null;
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
        throw new Error('Loading ' + id + ' failed: ' + (error.stack || error));
      }
      return module.exports;
    }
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
      component.onLoad?.();
    }
    function invoke(ctx, event, arg) {
      if (current) throw new Error('Reentrant component callback');
      current = ctx;
      nodes.beginFrame();
      try {
        if (event === 'awake') awake();
        else if (component) {
          switch (event) {
            case 'enable': component.onEnable?.(); break;
            case 'start':
              component.start?.();
              entry.launch?.(component, host);
              break;
            case 'update': {
              if (Object.keys(spec.shortcuts).length) {
                for (const key of ctx.getInput().keysPressed) {
                  if (Object.hasOwn(spec.shortcuts, key) && receiver[spec.shortcuts[key]]) {
                    ctx.scene.load(receiver[spec.shortcuts[key]]);
                    return;
                  }
                }
              }
              clock.tick(arg);
              component.update?.(arg);
              motions.tick(arg);
              clock.flush();
              component.lateUpdate?.(arg);
              break;
            }
            case 'click': component.onCanvasClick?.(arg); break;
            case 'disable': component.onDisable?.(); break;
            case 'destroy': component.onDestroy?.(); break;
          }
        }
        clock.flush();
      } finally {
        current = null;
        if (event === 'destroy') {
          nodes.dispose();
          motions.dispose();
          clock.dispose();
          cache.clear();
          frames.clear();
        }
      }
    }
    return invoke;
  }
  return {
    fields,
    onAwake(ctx) {
      const invoke = createInstance(this);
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
