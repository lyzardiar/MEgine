export function createTweens() {
    // Restarting one action must not scan every other live target. A callback
    // may restart its own Tween, so check the run identity before removing it.
    const running = new Map();
    const current = run => running.get(run.owner) === run;
    function finish(run) {
        if (current(run)) running.delete(run.owner);
    }
    const linear = t => t;
    const easings = {
        linear, fade: t => t * t * t * (t * (t * 6 - 15) + 10),
        quadIn: t => t * t, quadOut: t => 1 - (1 - t) ** 2,
        quadInOut: t => t < 0.5 ? 2 * t * t : 1 - (2 - 2 * t) ** 2 / 2,
        cubicIn: t => t ** 3,
        cubicOut: t => 1 - (1 - t) ** 3,
        cubicInOut: t => t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2,
        sineIn: t => 1 - Math.cos(t * Math.PI / 2),
        sineOut: t => Math.sin(t * Math.PI / 2),
        sineInOut: t => (1 - Math.cos(Math.PI * t)) / 2,
    };
    function copy(value) {
        if (value && typeof value === 'object') return value.clone ? value.clone() : { ...value };
        return value;
    }
    // A completed step returns its unused time. Null means it needs another tick.
    function sequence(actions) {
        return run => {
            let index = 0, step;
            return dt => {
                while (index < actions.length && current(run)) {
                    step ??= actions[index](run);
                    dt = step(dt);
                    if (dt === null) return null;
                    index++;
                    step = undefined;
                }
                return dt;
            };
        };
    }
    function timed(duration, update) {
        duration = Math.max(0, Number(duration) || 0);
        let elapsed = 0;
        return dt => {
            const left = duration - elapsed;
            const done = dt >= left || (dt > 0 && left - dt <= Number.EPSILON * duration * 4);
            elapsed = done ? duration : elapsed + dt;
            update(done ? 1 : elapsed / duration);
            return done ? Math.max(0, dt - left) : null;
        };
    }
    function transition(duration, props, options, relative) {
        return run => {
            const target = run.target;
            const channels = Object.entries(props).map(([key, value]) => {
                const start = copy(target[key]);
                if (typeof start === 'number' && typeof value === 'number') {
                    const delta = relative ? value : value - start;
                    return t => { target[key] = start + delta * t; };
                }
                if (start && value && typeof start === 'object' && typeof value === 'object') {
                    const components = ['x', 'y', 'z', 'w', 'r', 'g', 'b', 'a'].filter(k => k in value);
                    const keys = (components.length ? components : Object.keys(value)).filter(k => typeof value[k] === 'number' && typeof start[k] === 'number');
                    return t => {
                        const result = copy(start);
                        for (const k of keys) result[k] += (relative ? value[k] : value[k] - start[k]) * t;
                        target[key] = result;
                    };
                }
                return t => { if (t === 1) target[key] = copy(value); };
            });
            const ease = typeof options.easing === 'function' ? options.easing : easings[options.easing] || linear;
            options.onStart?.(target);
            return timed(duration, progress => {
                if (!current(run)) return;
                const t = ease(progress);
                for (const write of channels) write(t);
                options.onUpdate?.(target, progress);
                if (progress === 1 && current(run)) options.onComplete?.(target);
            });
        };
    }
    class Tween {
        constructor(target) { this.subject = target; this.actions = []; }
        target(value) { this.subject = value; return this; }
        add(action) { this.actions.push(action); return this; }
        to(time, props, options = {}) { return this.add(transition(time, props, options, false)); }
        by(time, props, options = {}) { return this.add(transition(time, props, options, true)); }
        delay(time) { return this.add(() => timed(time, () => {})); }
        set(props) {
            return this.add(run => dt => {
                for (const [key, value] of Object.entries(props)) run.target[key] = copy(value);
                return dt;
            });
        }
        call(fn, receiver, data) {
            return this.add(run => dt => { fn.call(receiver, run.target, data); return dt; });
        }
        then(other) { return this.add(sequence(other.actions.slice())); }
        sequence(...others) { return this.add(sequence(others.map(other => sequence(other.actions.slice())))); }
        parallel(...others) {
            const actions = others.map(other => sequence(other.actions.slice()));
            return this.add(run => {
                let steps = actions.map(action => action(run));
                return dt => {
                    let left = dt;
                    steps = steps.filter(step => {
                        if (!current(run)) return false;
                        const rest = step(dt);
                        if (rest === null) return true;
                        left = Math.min(left, rest);
                        return false;
                    });
                    return steps.length ? null : left;
                };
            });
        }
        union() { return this.add(sequence(this.actions.splice(0))); }
        repeat(count, other) {
            const action = other ? sequence(other.actions.slice()) : this.actions.pop();
            if (!action) return this;
            return this.add(run => {
                let remaining = Math.floor(count), step;
                return dt => {
                    while (remaining > 0 && current(run)) {
                        step ??= action(run);
                        const rest = step(dt);
                        if (rest === null) return null;
                        step = undefined;
                        remaining--;
                        // Instantaneous infinite loops run at most once per tick.
                        if (remaining === Infinity && rest === dt) return null;
                        dt = rest;
                        if (remaining === Infinity && dt === 0) return null;
                    }
                    return dt;
                };
            });
        }
        repeatForever(other) { return this.repeat(Infinity, other); }
        start() {
            this.stop();
            if (this.subject != null) {
                const run = { owner: this, target: this.subject };
                run.step = sequence(this.actions.slice())(run);
                running.set(this, run);
            }
            return this;
        }
        stop() { running.delete(this); return this; }
        static stopAllByTarget(target) {
            for (const run of running.values()) if (run.target === target) running.delete(run.owner);
        }
        static stopAll() { running.clear(); }
    }
    function tick(dt) {
        if (!Number.isFinite(dt) || dt < 0) return;
        for (const run of [...running.values()]) {
            if (!current(run)) continue;
            try { if (run.step(dt) !== null) finish(run); }
            catch (error) { finish(run); throw error; }
        }
    }
    return { tween: target => new Tween(target), Tween, tick, dispose: () => running.clear() };
}
