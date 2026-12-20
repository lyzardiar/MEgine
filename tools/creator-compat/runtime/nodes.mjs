export function createNodes(host, clock) {
    const nodes = new Map();
    const snapshots = new Map();
    let disposed = false;

    class Vec2 {
        constructor(x = 0, y = 0) { this.set(x, y); }
        set(x = 0, y = 0) {
            if (typeof x === 'object') ({ x, y } = x);
            this.x = x; this.y = y;
            return this;
        }
        clone() { return new Vec2(this); }
    }
    class Vec3 {
        constructor(x = 0, y = 0, z = 0) { this.set(x, y, z); }
        set(x = 0, y = 0, z = 0) {
            if (typeof x === 'object') ({ x, y, z = 0 } = x);
            this.x = x; this.y = y; this.z = z;
            return this;
        }
        clone() { return new Vec3(this); }
    }
    function frame(node) {
        if (disposed) throw new Error('Creator nodes have been disposed');
        let data = snapshots.get(node);
        if (!data) snapshots.set(node, data = {});
        return data;
    }
    function read(node, key, method) {
        const data = frame(node);
        if (!(key in data)) data[key] = host()[method](node.entity);
        return data[key];
    }
    function info(node) { return read(node, 'info', 'getNodeInfo'); }
    function transform(node) {
        const trs = read(node, 'transform', 'getTransform');
        if (!trs) throw new Error('Missing transform for ' + node.uuid);
        return trs;
    }
    function anchor(node) { return read(node, 'anchor', 'getAnchoredPosition'); }
    function writeTransform(node, trs) {
        host().setTransform(node.entity, trs);
        frame(node).transform = trs;
    }

    class Component {
        constructor() { this.node = null; }
        getComponent(type) { return this.node.getComponent(type); }
        getComponents(type) { return this.node.getComponents(type); }
        getComponentInChildren(type) { return this.node.getComponentInChildren(type); }
        getComponentsInChildren(type) { return this.node.getComponentsInChildren(type); }
        schedule(fn, interval = 0, repeat = Infinity, delay = 0) {
            return clock.schedule(this, fn, interval, repeat, delay);
        }
        scheduleOnce(fn, delay = 0) { return this.schedule(fn, 0, 0, delay); }
        unschedule(fn) { clock.unschedule(this, fn); }
        unscheduleAllCallbacks() { clock.unscheduleAll(this); }
    }
    class Label extends Component {
        get string() { return read(this.node, 'text', 'getText') ?? ''; }
        set string(value) {
            const text = String(value ?? '');
            const data = frame(this.node);
            host().setText(this.node.entity, text);
            data.text = text;
        }
    }
    // Both imported components are backed by MEngine Text. Preserve the markup
    // so the native rich-text parser can style the authored runs.
    class RichText extends Label {}
    class SpriteFrame {
        constructor(ref = null) { this.nativeRef = ref && { ...ref }; }
    }
    class Sprite extends Component {
        constructor() { super(); this._spriteFrame = null; }
        get spriteFrame() { return this._spriteFrame; }
        set spriteFrame(frameAsset) {
            frame(this.node);
            if (frameAsset != null && !(frameAsset instanceof SpriteFrame)) {
                throw new TypeError('Expected a SpriteFrame or null');
            }
            host().setImageSprite(this.node.entity, frameAsset?.nativeRef ?? null);
            this._spriteFrame = frameAsset ?? null;
        }
    }

    function bindComponent(node, instance) {
        if (instance.node && instance.node !== node) throw new Error('Component already attached');
        if (!node._components.includes(instance)) node._components.push(instance);
        instance.node = node;
        return instance;
    }
    function* components(node, type) {
        const native = info(node);
        if (!native) return;
        const name = typeof type === 'string' ? type.replace(/^cc\./, '') : null;
        const klass = name === null ? type : nativeTypes.get(name);
        const builtin = klass === Label || klass === RichText || klass === Sprite;
        for (const component of node._components) {
            if (typeof klass === 'function' ? component instanceof klass : component.constructor.name === name) {
                yield component;
            }
        }
        if (builtin && (klass === Sprite ? native.hasImage : native.hasText)) {
            yield nativeComponent(node, klass);
        } else if (klass === Component) {
            if (native.hasText) yield nativeComponent(node, Label);
            if (native.hasImage) yield nativeComponent(node, Sprite);
        }
    }
    const nativeTypes = new Map([['Label', Label], ['RichText', RichText], ['Sprite', Sprite], ['Component', Component]]);
    function nativeComponent(node, klass) {
        let instance = node._nativeComponents.get(klass);
        if (!instance) {
            instance = new klass();
            instance.node = node;
            node._nativeComponents.set(klass, instance);
        }
        return instance;
    }
    function* descendants(root) {
        const stack = [root], seen = new Set();
        while (stack.length) {
            const node = stack.pop();
            if (seen.has(node)) continue;
            seen.add(node);
            yield node;
            const children = node.children;
            for (let i = children.length - 1; i >= 0; i--) stack.push(children[i]);
        }
    }
    class Node {
        constructor(entity) {
            this.entity = Object.freeze({ lo: entity.lo, hi: entity.hi });
            this.uuid = String(entity.hi) + ':' + String(entity.lo);
            this._components = [];
            this._nativeComponents = new Map();
            this._logicalScale = null;
        }
        get name() { return info(this)?.name ?? ''; }
        get parent() { return nodeFor(info(this)?.parent); }
        get children() { return (info(this)?.children ?? []).map(nodeFor); }
        get active() { return Boolean(info(this)?.active); }
        set active(value) {
            const current = info(this);
            if (!current) return;
            const active = Boolean(value);
            host().setActive(this.entity, active);
            frame(this).info = { ...current, active };
        }
        get Visible() { return this.active; }
        set Visible(value) { this.active = value; }
        getChildByName(name) { return this.children.find(node => node.name === name) ?? null; }
        getChildByPath(path) {
            let node = this;
            for (const name of path.split('/').filter(Boolean)) {
                node = node.getChildByName(name);
                if (!node) break;
            }
            return node;
        }
        getComponent(type) { return components(this, type).next().value ?? null; }
        getComponents(type) { return Array.from(components(this, type)); }
        getComponentInChildren(type) {
            for (const node of descendants(this)) {
                const component = node.getComponent(type);
                if (component) return component;
            }
            return null;
        }
        getComponentsInChildren(type) {
            const result = [];
            for (const node of descendants(this)) {
                for (const component of components(node, type)) result.push(component);
            }
            return result;
        }
        get position() {
            const pos = transform(this).position, xy = anchor(this) ?? pos;
            return new Vec3(xy[0], xy[1], pos[2]);
        }
        set position(value) { this.setPosition(value); }
        setPosition(x, y, z) {
            if (typeof x === 'object') ({ x, y, z } = x);
            const trs = transform(this);
            z ??= trs.position[2];
            if (anchor(this)) {
                const xy = [x, y];
                host().setAnchoredPosition(this.entity, xy);
                frame(this).anchor = xy;
                if (z === trs.position[2]) return;
                [x, y] = trs.position;
            }
            writeTransform(this, { ...trs, position: [x, y, z] });
        }
        get scale() {
            const physical = transform(this).scale;
            const values = physical.map((v, i) => {
                const shadow = this._logicalScale;
                if (shadow && Math.fround(v) === Math.fround(shadow.physical[i])) return shadow.values[i];
                return v;
            });
            return new Vec3(...values);
        }
        set scale(value) { this.setScale(value); }
        setScale(x, y, z) {
            if (typeof x === 'object') ({ x, y, z } = x);
            const values = [x, y, z ?? this.scale.z];
            const physical = values.map(v => Math.abs(v) < 0.002 ? (v < 0 ? -0.002 : 0.002) : v);
            writeTransform(this, { ...transform(this), scale: physical });
            this._logicalScale = { physical, values };
        }
    }
    function nodeFor(entity) {
        if (!entity || disposed) return null;
        const key = String(entity.hi) + ':' + String(entity.lo);
        let node = nodes.get(key);
        if (!node) nodes.set(key, node = new Node(entity));
        return node;
    }
    function beginFrame() { snapshots.clear(); }
    function dispose() {
        for (const node of nodes.values()) {
            for (const component of [...node._components, ...node._nativeComponents.values()]) {
                clock.unscheduleAll(component);
            }
        }
        snapshots.clear();
        nodes.clear();
        disposed = true;
    }
    return {
        cc: { Vec2, Vec3, v2: (...args) => new Vec2(...args), v3: (...args) => new Vec3(...args),
            Component, Label, RichText, Sprite, SpriteFrame, Node },
        nodeFor, bindComponent, beginFrame, dispose,
    };
}
