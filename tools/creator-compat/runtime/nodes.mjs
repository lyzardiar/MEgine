export function createNodes(host, clock, scripts) {
    const nodes = new Map();
    const snapshots = new Map();
    let disposed = false;
    let activityCheck = 0;

    // Keep script-controlled randomness local to this cc module. A visual
    // effect may install its own generator without changing Math.random.
    let randomSource = Math.random;
    function setRandGenerator(source) {
        if (typeof source !== 'function') throw new TypeError('Expected a random generator function');
        randomSource = source;
    }
    function random() { return randomSource(); }
    function randomRange(min, max) { return min + (max - min) * random(); }
    function randomRangeInt(min, max) { return Math.floor(randomRange(min, max)); }

    // Property decorators on intact modules evaluate their type arguments
    // during module initialization, before there is a component instance.
    class PrimitiveType {
        constructor(name, fallback) { this.name = name; this.default = fallback; }
        toString() { return this.name; }
    }

    class Vec2 {
        constructor(x = 0, y = 0) { this.set(x, y); }
        set(x = 0, y = 0) {
            if (typeof x === 'object') ({ x, y } = x);
            this.x = x; this.y = y;
            return this;
        }
        clone() { return new Vec2(this); }
        lengthSqr() { return this.x * this.x + this.y * this.y; }
        length() { return Math.sqrt(this.lengthSqr()); }
        normalize() {
            const length = this.length();
            return length > 0 ? this.multiplyScalar(1 / length) : this;
        }
        multiplyScalar(s) { this.x *= s; this.y *= s; return this; }
        add(other) { this.x += other.x; this.y += other.y; return this; }
        subtract(other) { this.x -= other.x; this.y -= other.y; return this; }
        dot(other) { return this.x * other.x + this.y * other.y; }
        cross(other) { return this.x * other.y - this.y * other.x; }
        angle(other) {
            const lengths = Math.sqrt(this.lengthSqr() * (other.x * other.x + other.y * other.y));
            return lengths === 0 ? 0 : Math.acos(clamp(this.dot(other) / lengths, -1, 1));
        }
        static distance(a, b) {
            const dx = a.x - b.x, dy = a.y - b.y;
            return Math.sqrt(dx * dx + dy * dy);
        }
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
    function clamp(value, min, max) {
        return Math.min(Math.max(value, Math.min(min, max)), Math.max(min, max));
    }
    function Enum(values) {
        let last = -1;
        for (const key of Object.keys(values)) {
            if (/^-?\d+$/.test(key) || typeof values[key] !== 'number') continue;
            if (values[key] === -1) values[key] = last + 1;
            last = values[key];
            if (!Object.hasOwn(values, last)) {
                Object.defineProperty(values, last, { value: key, configurable: true });
            }
        }
        return values;
    }
    // Creator Color stores bytes in Uint8ClampedArray (round ties to even).
    // Reuse one conversion slot so a running tint tween allocates no arrays.
    const channel = new Uint8ClampedArray(1);
    function mixChannel(from, to, ratio, bytes) {
        const value = from + (to - from) * ratio;
        if (!bytes) return value;
        channel[0] = value;
        return channel[0];
    }
    class Color {
        constructor(r = 0, g = 0, b = 0, a = 255) {
            if (typeof r === 'object') ({ r, g, b, a = 255 } = r);
            this.r = r; this.g = g; this.b = b; this.a = a;
        }
        clone() { return new Color(this); }
        static lerp(out, from, to, ratio) {
            const bytes = out instanceof Color;
            const r = mixChannel(from.r, to.r, ratio, bytes);
            const g = mixChannel(from.g, to.g, ratio, bytes);
            const b = mixChannel(from.b, to.b, ratio, bytes);
            const a = mixChannel(from.a, to.a, ratio, bytes);
            out.r = r; out.g = g; out.b = b; out.a = a;
            return out;
        }
        lerp(to, ratio) { return Color.lerp(this, this, to, ratio); }
    }
    Color.WHITE = Object.freeze(new Color(255, 255, 255));
    Color.BLACK = Object.freeze(new Color(0, 0, 0));
    // A disabled graphic hides only its own drawing. Children, sibling
    // graphics and the node's input bindings must keep their own state.
    // Label and RichText are two views of the same native text component.
    const hiddenColors = new WeakMap();
    function nativeColor(node, key) {
        const data = frame(node);
        const rgba = hiddenColors.get(node)?.[key] ?? data[key] ?? info(node)?.[key];
        if (!rgba) throw new Error('Missing native ' + key + ' for ' + node.uuid);
        return rgba;
    }
    function setGraphicEnabled(node, key, method, enabled) {
        const hidden = hiddenColors.get(node);
        if (Boolean(enabled) === !hidden?.[key]) return;
        const rgba = nativeColor(node, key);
        const rendered = enabled ? rgba : [rgba[0], rgba[1], rgba[2], 0];
        host()[method](node.entity, rendered);
        frame(node)[key] = rendered;
        if (enabled) delete hidden[key];
        else if (hidden) hidden[key] = rgba;
        else hiddenColors.set(node, { [key]: rgba });
    }
    function readColor(node, key) {
        const rgba = nativeColor(node, key);
        return new Color(...rgba.map(v => Math.round(clamp(v, 0, 1) * 255)));
    }
    function writeColor(node, key, method, value) {
        const rgba = [value.r, value.g, value.b, value.a].map(v => {
            if (!Number.isFinite(v)) throw new RangeError(key + ' channels must be finite');
            return Math.round(clamp(v, 0, 255)) / 255;
        });
        const data = frame(node);
        const hidden = hiddenColors.get(node);
        if (hidden?.[key]) {
            hidden[key] = rgba;
            return;
        }
        host()[method](node.entity, rgba);
        data[key] = rgba;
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
    function rectRotation(node) { return read(node, 'rectRotation', 'getRectRotation'); }
    function writeTransform(node, trs) {
        host().setTransform(node.entity, trs);
        frame(node).transform = trs;
    }

    // The native scene retains the underlying assets. Track explicit script
    // references separately, including on immutable handles such as AudioClip.
    const assetRefs = new WeakMap();
    class Asset {
        get refCount() { return assetRefs.get(this) ?? 0; }
        addRef() {
            assetRefs.set(this, this.refCount + 1);
            return this;
        }
        decRef() {
            const count = this.refCount;
            if (count > 1) assetRefs.set(this, count - 1);
            else assetRefs.delete(this);
            return this;
        }
    }
    class Component {
        constructor() { this.node = null; }
        get isValid() {
            if (!this.node?.isValid) return false;
            if (this instanceof Sprite) return Boolean(info(this.node).hasImage);
            if (this instanceof Label) return Boolean(info(this.node).hasText);
            if (this instanceof UIOpacity) return groupAlpha(this.node) != null;
            if (this instanceof UITransform) return fixedRect(this.node) != null;
            return this.node._components.includes(this);
        }
        getComponent(type) { return this.node.getComponent(type); }
        addComponent(type) { return this.node.addComponent(type); }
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
    // Each clip is backed by a checked entity binding. The host is borrowed
    // on each call, even for clips cached by the game's sound pool.
    const audioEntities = new WeakMap();
    class AudioClip extends Asset {
        getDuration() {
            const target = audioEntities.get(this);
            if (!target || disposed) return 0;
            return host().audio?.getClipDuration2D?.(target) ?? 0;
        }
        get duration() { return this.getDuration(); }
        get isValid() { return this.getDuration() > 0; }
    }
    function audioClip(entity, path) {
        const clip = new AudioClip();
        audioEntities.set(clip, entity);
        clip.name = path.slice(path.lastIndexOf('/') + 1);
        return Object.freeze(clip);
    }
    let nextVoiceSlot = 0;
    class AudioSource extends Component {
        // Match me_audio::VOICE_LIMIT. The native mixer decides whether to
        // steal or reject an excess voice across all scripts in the session.
        static get maxAudioChannel() { return 32; }
        constructor() {
            super();
            this._clip = null;
            this._loop = false;
            this._volume = 1;
            this._voiceSlot = 0;
        }
        get clip() { return this._clip; }
        set clip(value) {
            if (this._clip === value) return;
            if (value != null && !audioEntities.has(value)) throw new TypeError('Expected an imported AudioClip');
            this.stop();
            this._clip = value ?? null;
        }
        get loop() { return this._loop; }
        set loop(value) {
            const loop = Boolean(value);
            if (loop === this._loop) return;
            this._loop = loop;
            this._updateVoice();
        }
        get volume() { return this._volume; }
        set volume(value) {
            if (typeof value !== 'number' || Number.isNaN(value)) return;
            const volume = Math.min(1, Math.max(0, value));
            if (volume === this._volume) return;
            this._volume = volume;
            this._updateVoice();
        }
        _updateVoice() {
            if (!disposed && this._voiceSlot) host().audio.updateVoice2D(this._voiceSlot, this.volume, this.loop);
        }
        _voiceState() {
            return !disposed && this._voiceSlot ? host().audio.getVoiceState2D(this._voiceSlot) : 'stopped';
        }
        get playing() { return this._voiceState() === 'playing'; }
        play() {
            if (!this.isValid) throw new Error('Invalid AudioSource');
            if (!this.clip) return;
            const audio = host().audio;
            if (this._voiceState() === 'paused') {
                audio.resumeVoice2D(this._voiceSlot);
                return;
            }
            // Slots are scoped to the native script VM. One-shots never use
            // a slot, even when the same clip is playing on this component.
            const slot = this._voiceSlot || ++nextVoiceSlot;
            if (!audio?.playVoice2D?.(audioEntities.get(this.clip), slot, this.volume, this.loop)) {
                throw new Error('Unavailable 2D AudioSource for ' + this.clip.name);
            }
            this._voiceSlot = slot;
        }
        pause() {
            if (this.playing) host().audio.pauseVoice2D(this._voiceSlot);
        }
        stop() {
            if (!disposed && this._voiceSlot) host().audio.stopVoice2D(this._voiceSlot);
            this._voiceSlot = 0;
        }
        playOneShot(clip, volumeScale = 1) {
            if (!this.isValid) throw new Error('Invalid AudioSource');
            const target = audioEntities.get(clip);
            if (!target) throw new TypeError('Expected an imported AudioClip');
            if (!Number.isFinite(volumeScale) || volumeScale < 0 || volumeScale > 1) {
                throw new RangeError('Expected one-shot volume in [0, 1]');
            }
            if (!host().audio?.playOneShot2D?.(target, volumeScale)) {
                throw new Error('Unavailable 2D AudioSource for ' + clip.name);
            }
        }
        destroy() {
            const list = this.node?._components;
            const i = list?.indexOf(this) ?? -1;
            if (i === -1) return false;
            clock.unscheduleAll(this);
            list.splice(i, 1);
            this.clip = null;
            return true;
        }
    }
    class Label extends Component {
        get enabled() { return !hiddenColors.get(this.node)?.textColor; }
        set enabled(value) { setGraphicEnabled(this.node, 'textColor', 'setTextColor', value); }
        get color() { return readColor(this.node, 'textColor'); }
        set color(value) { writeColor(this.node, 'textColor', 'setTextColor', value); }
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
    // This adapter covers fixed anchors. A stretched RectTransform cannot
    // expose its sizeDelta as a resolved UITransform content size.
    function fixedRect(node) {
        if (typeof host().getFixedRect !== 'function') return null;
        return read(node, 'fixedRect', 'getFixedRect');
    }
    // Value object used by Creator tweens. Euler angles are in degrees.
    class Quat {
        constructor(x = 0, y = 0, z = 0, w = 1) { this.set(x, y, z, w); }
        set(x, y, z, w) {
            if (typeof x === 'object') ({ x, y, z, w } = x);
            this.x = x; this.y = y; this.z = z; this.w = w;
            return this;
        }
        clone() { return new Quat(this); }
        static fromEuler(out, x, y, z) {
            if (![x, y, z].every(Number.isFinite)) throw new RangeError('Expected finite Euler angles');
            // Compose the local X, Z, Y turns in that order.
            const radians = Math.PI / 360;
            const s = Math.sin(z * radians), c = Math.cos(z * radians);
            if (x === 0 && y === 0) return Object.assign(out, { x: 0, y: 0, z: s, w: c });
            const i = Math.sin(x * radians), r = Math.cos(x * radians);
            const a = c * i, b = s * i, k = s * r, w = c * r;
            const j = Math.sin(y * radians), t = Math.cos(y * radians);
            return Object.assign(out, {
                x: t * a + j * k, y: t * b + j * w,
                z: t * k - j * a, w: t * w - j * b,
            });
        }
    }
    class Size {
        constructor(width = 0, height = 0) {
            if (typeof width === 'object') ({ width, height } = width);
            this.width = width; this.height = height;
        }
        clone() { return new Size(this); }
        get x() { return this.width; }
        get y() { return this.height; }
    }
    class Rect {
        constructor(x = 0, y = 0, width = 0, height = 0) {
            if (typeof x === 'object') ({ x, y, width, height } = x);
            this.x = x; this.y = y; this.width = width; this.height = height;
        }
        get xMin() { return this.x; }
        get yMin() { return this.y; }
        get xMax() { return this.x + this.width; }
        get yMax() { return this.y + this.height; }
        get center() { return new Vec2(this.x + this.width * 0.5, this.y + this.height * 0.5); }
        contains(p) { return p.x >= this.x && p.y >= this.y && p.x <= this.xMax && p.y <= this.yMax; }
        clone() { return new Rect(this); }
    }
    class UITransform extends Component {
        convertToWorldSpaceAR(point, out = new Vec3()) {
            return transformPoint(this.node, point, out, false);
        }
        convertToNodeSpaceAR(point, out = new Vec3()) {
            return transformPoint(this.node, point, out, true);
        }
        _fixed() {
            const rect = fixedRect(this.node);
            if (!rect) throw new Error('Only fixed RectTransforms have a content size in this host');
            return rect;
        }
        _write(width, height, ax, ay) {
            const values = [width, height, ax, ay];
            if (!values.every(Number.isFinite) || width < 0 || height < 0 || width > 1e6 || height > 1e6 ||
                ax < 0 || ax > 1 || ay < 0 || ay > 1) throw new RangeError('Invalid fixed UITransform rectangle');
            const row = values.map(Math.fround);
            if (row.every((v, i) => v === this._fixed()[i])) return;
            host().setFixedRect(this.node.entity, row);
            frame(this.node).fixedRect = row;
        }
        get width() { return this._fixed()[0]; }
        set width(width) { this.setContentSize(width, this.height); }
        get height() { return this._fixed()[1]; }
        set height(height) { this.setContentSize(this.width, height); }
        get contentSize() { return new Size(this.width, this.height); }
        set contentSize(size) { this.setContentSize(size); }
        get anchorX() { return this._fixed()[2]; }
        set anchorX(x) { this.setAnchorPoint(x, this.anchorY); }
        get anchorY() { return this._fixed()[3]; }
        set anchorY(y) { this.setAnchorPoint(this.anchorX, y); }
        get anchorPoint() { return new Vec2(this.anchorX, this.anchorY); }
        set anchorPoint(p) { this.setAnchorPoint(p); }
        setContentSize(width, height) {
            if (typeof width === 'object') ({ width, height } = width);
            this._write(width, height, this.anchorX, this.anchorY);
        }
        setAnchorPoint(x, y) {
            if (typeof x === 'object') ({ x, y } = x);
            this._write(this.width, this.height, x, y);
        }
        getBoundingBox() {
            // Parent-local AABB of this rectangle only, including signed scale,
            // non-central pivot and the native RectTransform Z angle.
            const [w, h, ax, ay] = this._fixed();
            const pos = this.node.position, scale = this.node.scale;
            const radians = this.node.angle * (Math.PI / 180);
            const cos = Math.cos(radians), sin = Math.sin(radians);
            const x = w * scale.x, y = h * scale.y;
            const width = Math.abs(x * cos) + Math.abs(y * sin);
            const height = Math.abs(y * cos) + Math.abs(x * sin);
            const cx = x * (0.5 - ax), cy = y * (0.5 - ay);
            return new Rect(pos.x + cx * cos - cy * sin - width / 2,
                pos.y + cx * sin + cy * cos - height / 2, width, height);
        }
    }

    function groupAlpha(node) { return read(node, 'groupAlpha', 'getCanvasGroupAlpha'); }
    // Explicitly attached Layout components work on the imported, fixed
    // RectTransforms. Staged positions and sizes remain visible this frame.
    const layouts = new Set();
    class Layout extends Component {
        static Type = Object.freeze({ NONE: 0, HORIZONTAL: 1, VERTICAL: 2, GRID: 3 });
        static ResizeMode = Object.freeze({ NONE: 0, CONTAINER: 1, CHILDREN: 2 });
        static AxisDirection = Object.freeze({ HORIZONTAL: 0, VERTICAL: 1 });
        static VerticalDirection = Object.freeze({ BOTTOM_TO_TOP: 0, TOP_TO_BOTTOM: 1 });
        static HorizontalDirection = Object.freeze({ LEFT_TO_RIGHT: 0, RIGHT_TO_LEFT: 1 });
        static Constraint = Object.freeze({ NONE: 0, FIXED_ROW: 1, FIXED_COL: 2 });
        constructor() {
            super();
            this.enabled = true;
            this.type = Layout.Type.NONE;
            this.resizeMode = Layout.ResizeMode.NONE;
            this.cellSize = new Size(40, 40);
            this.startAxis = Layout.AxisDirection.HORIZONTAL;
            this.horizontalDirection = Layout.HorizontalDirection.LEFT_TO_RIGHT;
            this.verticalDirection = Layout.VerticalDirection.TOP_TO_BOTTOM;
            this.constraint = Layout.Constraint.NONE;
            this.constraintNum = 2;
            this.spacingX = this.spacingY = 0;
            this.paddingLeft = this.paddingRight = this.paddingTop = this.paddingBottom = 0;
            this.affectedByScale = false;
        }
        updateLayout() {
            if (!this.enabled || this.type === Layout.Type.NONE || !this.node.activeInHierarchy) return;
            const box = this.node.getComponent(UITransform);
            if (!box) throw new Error('Layout requires a fixed UITransform');
            const children = this.node.children.filter(child => child.active);
            if (!children.length) return;
            const grid = this.type === Layout.Type.GRID;
            const vertical = grid ? this.startAxis === Layout.AxisDirection.VERTICAL : this.type === Layout.Type.VERTICAL;
            const main = vertical ? 1 : 0, cross = 1 - main;
            const reverse = [this.horizontalDirection === 1, this.verticalDirection === 1];
            const padding = [[this.paddingLeft, this.paddingRight], [this.paddingBottom, this.paddingTop]];
            const gap = [this.spacingX, this.spacingY];
            const size = [box.width, box.height];
            const anchor = [box.anchorX, box.anchorY];
            const inset = axis => padding[axis][0] + padding[axis][1];
            if (![...gap, ...padding[0], ...padding[1]].every(Number.isFinite)) {
                throw new RangeError('Layout spacing and padding must be finite');
            }
            let limit = Infinity;
            if (grid && this.constraint !== Layout.Constraint.NONE) {
                if (!Number.isInteger(this.constraintNum) || this.constraintNum < 1) {
                    throw new RangeError('Layout constraintNum must be a positive integer');
                }
                const fixedMain = this.constraint === (vertical ? Layout.Constraint.FIXED_ROW : Layout.Constraint.FIXED_COL);
                limit = fixedMain ? this.constraintNum : Math.ceil(children.length / this.constraintNum);
            }
            const available = size[main] - inset(main);
            const rows = [];
            let row;
            for (const child of children) {
                const rect = child.getComponent(UITransform);
                if (!rect) throw new Error('Layout child requires a fixed UITransform: ' + child.name);
                const scale = this.affectedByScale ? child.scale : { x: 1, y: 1 };
                const axes = [Math.abs(scale.x), Math.abs(scale.y)];
                const dims = [rect.width, rect.height];
                if (this.resizeMode === Layout.ResizeMode.CHILDREN) {
                    if (grid) rect.setContentSize(this.cellSize);
                    else if (axes[main] > 0) {
                        dims[main] = Math.max(0, (available - (children.length - 1) * gap[main]) / children.length / axes[main]);
                        rect.setContentSize(...dims);
                    }
                }
                const extent = [rect.width * axes[0], rect.height * axes[1]];
                if (!row || row.items.length >= limit ||
                    (grid && limit === Infinity && row.used + gap[main] + extent[main] > available + 1e-6)) {
                    row = { items: [], used: 0, depth: 0 };
                    rows.push(row);
                }
                const offset = row.used + (row.items.length ? gap[main] : 0);
                const pivot = [scale.x < 0 ? 1 - rect.anchorX : rect.anchorX, scale.y < 0 ? 1 - rect.anchorY : rect.anchorY];
                row.items.push({ child, offset, extent, pivot });
                row.used = offset + extent[main];
                row.depth = Math.max(row.depth, extent[cross]);
            }
            if (this.resizeMode === Layout.ResizeMode.CONTAINER) {
                if (grid) {
                    size[cross] = inset(cross) + rows.reduce((sum, line) => sum + line.depth, 0) + (rows.length - 1) * gap[cross];
                } else size[main] = inset(main) + rows[0].used;
                box.setContentSize(Math.max(0, size[0]), Math.max(0, size[1]));
            }
            const position = (item, axis, offset) => Math.fround(reverse[axis]
                ? size[axis] * (1 - anchor[axis]) - padding[axis][1] - offset - (1 - item.pivot[axis]) * item.extent[axis]
                : -size[axis] * anchor[axis] + padding[axis][0] + offset + item.pivot[axis] * item.extent[axis]);
            let depth = 0;
            for (const line of rows) {
                for (const item of line.items) {
                    const p = item.child.position;
                    const xy = [p.x, p.y];
                    xy[main] = position(item, main, item.offset);
                    if (grid) xy[cross] = position(item, cross, depth);
                    if (p.x !== xy[0] || p.y !== xy[1]) item.child.setPosition(xy[0], xy[1], p.z);
                }
                depth += line.depth + gap[cross];
            }
        }
    }
    function flushLayouts() {
        for (const layout of layouts) {
            if (!layout.isValid) layouts.delete(layout);
            else layout.updateLayout();
        }
    }

    class UIOpacity extends Component {
        get opacity() { return groupAlpha(this.node) * 255; }
        set opacity(value) {
            if (!Number.isFinite(value)) throw new RangeError('UIOpacity.opacity must be finite');
            const alpha = clamp(value, 0, 255) / 255;
            const data = frame(this.node);
            host().setCanvasGroupAlpha(this.node.entity, alpha);
            data.groupAlpha = alpha;
        }
    }
    class SpriteFrame extends Asset {
        constructor(ref = null) { super(); this.nativeRef = ref && { ...ref }; }
    }
    class Sprite extends Component {
        constructor() { super(); this._spriteFrame = null; }
        get enabled() { return !hiddenColors.get(this.node)?.imageColor; }
        set enabled(value) { setGraphicEnabled(this.node, 'imageColor', 'setImageColor', value); }
        get color() { return readColor(this.node, 'imageColor'); }
        set color(value) { writeColor(this.node, 'imageColor', 'setImageColor', value); }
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
        const klass = name === null ? type : nativeTypes.get(name) ?? scripts?.classes.get(name);
        const builtin = klass === Label || klass === RichText || klass === Sprite;
        for (const component of node._components) {
            if (typeof klass === 'function' ? component instanceof klass : component.constructor.name === name) {
                yield component;
            }
        }
        if (builtin && (klass === Sprite ? native.hasImage : native.hasText)) {
            yield nativeComponent(node, klass);
        } else if (klass === UIOpacity && groupAlpha(node) != null) {
            yield nativeComponent(node, UIOpacity);
        } else if (klass === UITransform && fixedRect(node) != null) {
            yield nativeComponent(node, UITransform);
        } else if (klass === Component) {
            if (native.hasText) yield nativeComponent(node, Label);
            if (native.hasImage) yield nativeComponent(node, Sprite);
            if (groupAlpha(node) != null) yield nativeComponent(node, UIOpacity);
            if (fixedRect(node) != null) yield nativeComponent(node, UITransform);
        }
    }
    const nativeTypes = new Map([['Layout', Layout], ['AudioSource', AudioSource], ['Label', Label], ['RichText', RichText], ['Sprite', Sprite], ['UIOpacity', UIOpacity], ['UITransform', UITransform], ['Component', Component]]);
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
    // Anchored positions use Creator local coordinates for fixed-pivot UI.
    // Compose ancestor transforms from the nearest parent towards the root.
    // Apply each local TRS in hierarchy order. A single rotation and scale
    // cannot represent two independently rotated, non-uniformly scaled parents.
    function transformPoint(node, point, out, inverse) {
        const chain = [], seen = new Set();
        for (let current = node; current; current = current.parent) {
            if (seen.has(current)) throw new Error('Cycle in worldPosition parent chain');
            seen.add(current);
            chain.push(current);
        }
        let { x, y, z = 0 } = point;
        if (inverse) chain.reverse();
        for (const current of chain) {
            const trs = transform(current);
            const [qx, qy, qz, qw] = trs.rotation;
            if (Math.abs(qx) + Math.abs(qy) > 1e-6) {
                throw new Error('worldPosition requires a planar rotation: ' + current.name);
            }
            // An imported Canvas Z rotation is also present in the original
            // transform. Prefer the authored/staged RectTransform, even at 0°.
            const angle = typeof host().getRectRotation === 'function' ? rectRotation(current) : null;
            const r = angle != null ? (angle % 360) * (Math.PI / 180) : 2 * Math.atan2(qz, qw);
            const c = Math.cos(r), s = Math.sin(r);
            const [sx, sy, sz] = trs.scale;
            const [px, py] = anchor(current) ?? trs.position;
            const pz = trs.position[2];
            if (inverse) {
                if (sx === 0 || sy === 0 || sz === 0) {
                    throw new Error('Cannot invert worldPosition under a zero-scale ancestor');
                }
                const dx = x - px, dy = y - py;
                x = (c * dx + s * dy) / sx;
                y = (c * dy - s * dx) / sy;
                z = (z - pz) / sz;
            } else {
                const dx = sx * x, dy = sy * y;
                x = px + c * dx - s * dy;
                y = py + s * dx + c * dy;
                z = pz + sz * z;
            }
        }
        return out.set(x, y, z);
    }
    // Per-instance event lists. A dispatch observes its starting length, but
    // listeners removed by a callback are skipped even in a nested emit.
    class EventTarget {
        on(type, callback, target) { return this._bindEvent(type, callback, target, false); }
        _bindEvent(type, callback, target, once) {
            if (typeof callback !== 'function') throw new TypeError('Expected an event callback');
            if (this.hasEventListener(type, callback, target)) return callback;
            const events = this._events ??= new Map();
            let list = events.get(type);
            if (!list) events.set(type, list = []);
            list.push({ callback, target, once, removed: false });
            return callback;
        }
        once(type, callback, target) { return this._bindEvent(type, callback, target, true); }
        hasEventListener(type, callback, target) {
            const list = this._events?.get(type);
            return Boolean(list?.some(e => !e.removed && (!callback || (e.callback === callback && e.target === target))));
        }
        _removeListeners(type, match) {
            const list = this._events?.get(type);
            if (!list) return;
            for (const e of list) if (match(e)) e.removed = true;
            const kept = list.filter(e => !e.removed);
            if (kept.length) this._events.set(type, kept);
            else this._events.delete(type);
        }
        off(type, callback, target) {
            this._removeListeners(type, e => !callback || (e.callback === callback && e.target === target));
        }
        targetOff(target) {
            if (!this._events) return;
            for (const type of this._events.keys()) this._removeListeners(type, e => e.target === target);
        }
        emit(type, ...args) {
            if (disposed) return;
            const list = this._events?.get(type);
            if (!list) return;
            for (let i = 0, end = list.length; i < end && !disposed; ++i) {
                const e = list[i];
                if (e.removed) continue;
                const invalid = (e.target instanceof Node || e.target instanceof Component) && !e.target.isValid;
                if (e.once || invalid) this.off(type, e.callback, e.target);
                if (!invalid) e.callback.apply(e.target, args);
            }
        }
    }

    // A prefab pool uses the inactive direct children of a dedicated native
    // container. Render order and entity identities stay fixed. Detached nodes
    // are hidden until the source completes its (possibly async) initialization.
    const pools = new WeakMap(), containers = new WeakMap(), slots = new WeakMap();
    class Prefab extends Asset {
        constructor(name = '') { super(); this.name = name; }
        get isValid() { return !disposed && !!pools.get(this)?.parent.isValid; }
    }
    function prefabPool(parent, { name, prepare, attach, recycleHost } = {}) {
        if (!(parent instanceof Node) || !parent.isValid || containers.has(parent) || slots.has(parent)) {
            throw new Error('Expected an unused native list container');
        }
        if ([prepare, attach].some(fn => fn !== undefined && typeof fn !== 'function')) {
            throw new TypeError('Prefab hooks must be functions');
        }
        const items = parent.children;
        if (!items.length || new Set(items).size !== items.length ||
            items.some(item => !item?.isValid || item === parent || item.active || item.parent !== parent ||
                slots.has(item) || containers.has(item))) {
            throw new Error('Expected distinct inactive prefab instances under ' + parent.name);
        }
        // An external object pool may issue several requests before any
        // Promise has resolved. It owns the free list and returns individual
        // instances to an inactive storage node in arbitrary order.
        if (recycleHost !== undefined) {
            if (!(recycleHost instanceof Node) || !recycleHost.isValid || recycleHost.active ||
                recycleHost.children.length || containers.has(recycleHost) || slots.has(recycleHost) ||
                recycleHost === parent || items.includes(recycleHost) || prepare || attach) {
                throw new Error('A recycling prefab pool requires a separate empty inactive host and no list hooks');
            }
            const seen = new Set();
            for (let node = recycleHost.parent; node; node = node.parent) {
                if (seen.has(node) || node === parent) throw new Error('Invalid recycling host hierarchy');
                seen.add(node);
            }
        }
        const asset = new Prefab(name ?? parent.name);
        const list = { parent, items, size: 0, pending: null, prepare, attach, busy: false, recycleHost };
        if (recycleHost) containers.set(recycleHost, list);
        pools.set(asset, list);
        containers.set(parent, list);
        for (const item of items) slots.set(item, { list, attached: false, active: false });
        return asset;
    }
    function instantiate(prefab) {
        const list = pools.get(prefab);
        if (!list || !prefab.isValid) throw new Error('Expected a live registered Prefab');
        if (list.busy || list.pending) throw new Error('Finish the previous prefab before instantiating another');
        const item = list.items[list.size];
        if (!item) throw new RangeError('Prefab capacity exceeded: ' + prefab.name);
        if (!item.isValid) throw new Error('Missing prefab instance for ' + prefab.name);
        const slot = slots.get(item);
        if (list.recycleHost) {
            if (!list.recycleHost.isValid || list.recycleHost.active) throw new Error('Missing inactive recycling host');
            ++list.size;
            slot.issued = slot.active = true;
            return item;
        }
        slot.active = true;
        list.busy = true;
        try {
            list.prepare?.(item, list.size);
            list.pending = item;
            return item;
        } catch (error) {
            slot.active = false;
            throw error;
        } finally { list.busy = false; }
    }
    // Hosts may abandon a failed async refresh before it publishes the item.
    function cancelPrefab(item) {
        const slot = slots.get(item);
        if (!slot || slot.list.busy || slot.list.pending !== item || !item.isValid) return false;
        slot.list.pending = null;
        slot.active = false;
        return true;
    }
    // Keep physical entities under their authored parent. The inactive
    // storage parent is visible to the script, never to the renderer.
    function transferInstance(list, parent, item) {
        const slot = slots.get(item);
        if (slot?.list !== list || !slot.issued || !item.isValid || !list.parent.isValid ||
            !list.recycleHost.isValid || list.recycleHost.active) {
            throw new Error('Expected an issued instance of this recycling pool');
        }
        const park = parent === list.recycleHost;
        if (park ? slot.parked : slot.attached) return;
        if (slot.attached) slot.active = item.active;
        writeActive(item, !park && slot.active);
        slot.parked = park;
        slot.attached = !park;
    }
    function attachInstance(parent, item) {
        const list = containers.get(parent);
        if (list?.recycleHost) return transferInstance(list, parent, item);
        if (!list || list.busy || !item || list.pending !== item || !parent.isValid || !item.isValid) {
            throw new Error('addChild requires the pending instance of this native prefab list');
        }
        const slot = slots.get(item);
        list.busy = true;
        try {
            list.attach?.(item, list.size);
            writeActive(item, slot.active);
            slot.attached = true;
            ++list.size;
        } catch (error) {
            slot.active = false;
            throw error;
        } finally {
            list.busy = false;
            list.pending = null;
        }
    }
    function clearInstances(parent) {
        const list = containers.get(parent);
        if (!list || list.recycleHost || list.pending || list.busy || !parent.isValid) {
            throw new Error('removeAllChildren requires an idle native prefab list');
        }
        while (list.size) {
            const item = list.items[list.size - 1];
            writeActive(item, false);
            const slot = slots.get(item);
            slot.attached = slot.active = false;
            --list.size;
        }
    }
    function writeActive(node, active) {
        const current = info(node);
        if (!current) return;
        host().setActive(node.entity, active);
        frame(node).info = { ...current, active };
    }

    class Node extends EventTarget {
        constructor(entity) {
            super();
            this.entity = Object.freeze({ lo: entity.lo, hi: entity.hi });
            this.uuid = String(entity.hi) + ':' + String(entity.lo);
            this._components = [];
            this._nativeComponents = new Map();
        }
        get isValid() { return !disposed && Boolean(info(this)); }
        get name() { return info(this)?.name ?? ''; }
        get parent() {
            const slot = slots.get(this);
            if (slot?.parked) return slot.list.recycleHost;
            if (slot?.attached === false) return null;
            return nodeFor(info(this)?.parent);
        }
        get children() {
            const list = containers.get(this);
            if (list?.recycleHost) {
                const key = this === list.recycleHost ? 'parked' : 'attached';
                return disposed ? [] : list.items.filter(item => slots.get(item)[key]);
            }
            if (list) return disposed ? [] : list.items.slice(0, list.size);
            return (info(this)?.children ?? []).map(nodeFor);
        }
        addChild(item) { attachInstance(this, item); }
        removeAllChildren() { clearInstances(this); }
        get activeInHierarchy() {
            // Native NodeInfo exposes activeSelf. Include staged parent changes
            // from this callback without allocating a Set on every pose check.
            const check = ++activityCheck;
            for (let node = this; node; node = node.parent) {
                if (!node.active || slots.get(node)?.attached === false) return false;
                const snapshot = frame(node);
                if (snapshot.visited === check) throw new Error('Cycle in activeInHierarchy parent chain');
                snapshot.visited = check;
            }
            return true;
        }
        get active() {
            const slot = slots.get(this);
            return slot && !slot.attached ? slot.active : Boolean(info(this)?.active);
        }
        set active(value) {
            if (value && containers.get(this)?.recycleHost === this) {
                throw new Error('A recycling host must remain inactive');
            }
            const slot = slots.get(this);
            if (slot && !slot.attached) slot.active = Boolean(value);
            else writeActive(this, Boolean(value));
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
        addComponent(type) {
            if (type === Layout || type === 'Layout' || type === 'cc.Layout') {
                if (this.getComponent(Layout)) throw new Error('Duplicate Layout on ' + this.name);
                if (!this.getComponent(UITransform)) throw new Error('Layout requires a fixed UITransform');
                const layout = bindComponent(this, new Layout());
                layouts.add(layout);
                return layout;
            }
            if (type === AudioSource || type === 'AudioSource' || type === 'cc.AudioSource') {
                return bindComponent(this, new AudioSource());
            }
            const Skeleton = nativeTypes.get('sp.Skeleton');
            if (Skeleton && (type === Skeleton || type === 'sp.Skeleton')) {
                if (this.getComponent(Skeleton)) throw new Error('Duplicate sp.Skeleton on ' + this.name);
                const image = this.getComponent(Sprite);
                if (!image) throw new Error('sp.Skeleton requires an imported UiImage on ' + this.name);
                return bindComponent(this, new Skeleton(image));
            }
            if (type !== UIOpacity && type !== 'UIOpacity' && type !== 'cc.UIOpacity') {
                if (scripts) return scripts.attach(this, type);
                throw new Error('Unsupported addComponent: ' + (type?.name ?? type));
            }
            const opacity = this.getComponent(UIOpacity);
            if (!opacity) throw new Error('UIOpacity requires an imported CanvasGroup on ' + this.name);
            return opacity;
        }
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
        get position() { return this.getPosition(); }
        getPosition(out = new Vec3()) {
            const pos = transform(this).position, xy = anchor(this) ?? pos;
            return out.set(xy[0], xy[1], pos[2]);
        }
        get angle() {
            const degrees = rectRotation(this);
            if (degrees == null) throw new Error('Node.angle requires a Canvas RectTransform on ' + this.name);
            return degrees;
        }
        set angle(degrees) {
            if (!Number.isFinite(degrees) || !Number.isFinite(Math.fround(degrees))) {
                throw new RangeError('Node.angle must be a finite RectTransform angle');
            }
            if (rectRotation(this) == null) throw new Error('Node.angle requires a Canvas RectTransform on ' + this.name);
            host().setRectRotation(this.entity, degrees);
            frame(this).rectRotation = Math.fround(degrees);
        }
        get rotation() { return this.getRotation(); }
        set rotation(value) { this.setRotation(value); }
        getRotation(out = new Quat()) { return Quat.fromEuler(out, 0, 0, this.angle); }
        setRotation(x, y, z, w) {
            if (typeof x === 'object') ({ x, y, z, w } = x);
            // RectTransform has one rotational degree of freedom. Accept
            // unnormalised tween samples but never silently discard a tilt.
            const length = Math.hypot(z, w);
            if (![x, y, z, w, length].every(Number.isFinite) || length < 1e-8 ||
                Math.hypot(x, y) > 1e-7 * length) {
                throw new RangeError('Expected a finite nonzero quaternion for a Canvas Z rotation');
            }
            this.angle = Math.atan2(z, w) * (360 / Math.PI);
        }
        get eulerAngles() { return new Vec3(0, 0, this.angle); }
        set eulerAngles(angles) { this.setRotationFromEuler(angles); }
        setRotationFromEuler(x, y, z) {
            if (typeof x === 'object') ({ x, y, z } = x);
            if (x !== 0 || y !== 0) throw new RangeError('Only a Canvas Z rotation is supported');
            this.angle = z;
        }
        set position(value) { this.setPosition(value); }
        get worldPosition() { return this.getWorldPosition(); }
        set worldPosition(value) { this.setWorldPosition(value); }
        getWorldPosition(out = new Vec3()) {
            return transformPoint(this.parent, this.position, out, false);
        }
        setWorldPosition(x, y, z) {
            if (typeof x === 'object') ({ x, y, z } = x);
            const local = transformPoint(this.parent, { x, y, z }, new Vec3(), true);
            this.setPosition(local.x, local.y, z === undefined ? undefined : local.z);
        }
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
        get scale() { return this.getScale(); }
        getScale(out = new Vec3()) { return out.set(...transform(this).scale); }
        set scale(value) { this.setScale(value); }
        setScale(x, y, z) {
            if (typeof x === 'object') ({ x, y, z } = x);
            // Native Canvas explicitly skips collapsed subtrees. Preserving zero
            // avoids a one-pixel sliver of the back face after a card flips.
            writeTransform(this, { ...transform(this), scale: [x, y, z ?? this.scale.z] });
        }
    }
    function nodeFor(entity) {
        if (!entity || disposed) return null;
        const key = String(entity.hi) + ':' + String(entity.lo);
        let node = nodes.get(key);
        if (!node) nodes.set(key, node = new Node(entity));
        return node;
    }
    function isValid(value) {
        if (value instanceof Component || value instanceof Node || value instanceof Prefab) return value.isValid;
        return value != null;
    }
    // Resolve the nearest live Canvas of the script owner. Logical size
    // already includes the native scaling mode, aspect ratio and resize.
    const view = {
        getVisibleSize() {
            const ctx = host(), owner = nodeFor(ctx.entity);
            if (!owner || typeof ctx.getCanvasSize !== 'function') {
                throw new Error('view.getVisibleSize requires an active Canvas host');
            }
            const snapshot = frame(owner);
            if (snapshot.visible) return snapshot.visible.clone();
            const visited = new Set();
            for (let node = owner; node; node = node.parent) {
                if (visited.has(node)) throw new Error('Cycle resolving the visible Canvas');
                visited.add(node);
                const size = ctx.getCanvasSize(node.entity);
                if (size == null) continue;
                const [w, h] = size;
                if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
                    throw new RangeError('Invalid Canvas logical size');
                }
                snapshot.visible = new Size(w, h);
                return snapshot.visible.clone();
            }
            throw new Error('view.getVisibleSize requires a resolved Canvas in the owner hierarchy');
        },
    };
    function beginFrame() { snapshots.clear(); }
    function dispose(audio) {
        for (const node of nodes.values()) {
            node._events?.clear();
            for (const component of [...node._components, ...node._nativeComponents.values()]) {
                if (component instanceof AudioSource && component._voiceSlot) audio?.stopVoice2D(component._voiceSlot);
                clock.unscheduleAll(component);
            }
        }
        layouts.clear();
        snapshots.clear();
        nodes.clear();
        disposed = true;
    }
    return {
        cc: { view, EventTarget, Quat, quat: (...args) => new Quat(...args), Vec2, Vec3, v2: (...args) => new Vec2(...args), v3: (...args) => new Vec3(...args),
            Asset, Component, Label, RichText, Sprite, SpriteFrame, Node, UIOpacity, UITransform, Layout, AudioClip, AudioSource, Prefab, instantiate, isValid,
            Size, Rect, size: (...args) => new Size(...args), rect: (...args) => new Rect(...args),
            random, randomRange, randomRangeInt, setRandGenerator,
            CCInteger: new PrimitiveType('Integer', 0), CCFloat: new PrimitiveType('Float', 0),
            CCBoolean: new PrimitiveType('Boolean', false), CCString: new PrimitiveType('String', ''),
            Color, color: (...args) => new Color(...args), clamp, Enum },
        registerSkeleton(type) { nativeTypes.set('sp.Skeleton', type); },
        nodeFor, bindComponent, audioClip, prefabPool, cancelPrefab, beginFrame, flushLayouts, dispose,
    };
}
