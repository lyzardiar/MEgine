(() => {
    const {create, defineProperty, freeze, getOwnPropertyDescriptor, getPrototypeOf, prototype} = Object;
    const ownKeys = Reflect.ownKeys;
    const isArray = Array.isArray;
    const Seen = Map;
    const TypeError = globalThis.TypeError;
    const remember = Function.call.bind(Map.prototype.set);
    const known = Function.call.bind(Map.prototype.get);
    const forget = Function.call.bind(Map.prototype.delete);
    const each = Function.call.bind(Map.prototype.forEach);
    const apply = Reflect.apply;
    const ReferenceError = globalThis.ReferenceError;
    const registry = new Seen();
    const fieldResolvers = new Seen();
    let current = null;

    function clone(value, seen, root) {
        if (value === null || typeof value !== "object") return value;
        const existing = known(seen, value);
        if (existing) return existing;

        const array = isArray(value);
        const proto = getPrototypeOf(value);
        if (!root && !array && proto !== prototype && proto !== null) {
            throw new TypeError("behavior instance data must use plain objects or arrays");
        }
        const copy = array ? [] : create(null);
        remember(seen, value, copy);
        const keys = ownKeys(value);
        for (let i = 0; i < keys.length; i++) {
            const key = keys[i];
            if (root && key === "fields" || array && key === "length") continue;
            const property = getOwnPropertyDescriptor(value, key);
            if ("value" in property) {
                property.value = clone(property.value, seen, false);
                property.writable = true;
            }
            property.configurable = true;
            defineProperty(copy, key, property);
        }
        if (array) copy.length = value.length;
        return copy;
    }

    function inspect(template) {
        if (typeof template !== "function") {
            if (template === null || typeof template !== "object" || isArray(template)) throw new TypeError("expected a default behavior object");
            return template;
        }
        const marker = getOwnPropertyDescriptor(template, "__mengine_component");
        if (marker?.value !== true || typeof template.__mengine_object !== "function" || !template.prototype) {
            throw new TypeError("expected a default behavior object or @component class");
        }
        return template.prototype;
    }

    function instantiate(template) {
        if (typeof template !== "function") return clone(template, new Seen(), true);
        const value = new template();
        if (getPrototypeOf(value) !== template.prototype) throw new TypeError("component constructor must initialize this");
        return value;
    }

    // One registry per VM. An instance can outlive its slot in script code, but
    // its object handles must lose access to the host as soon as it is retired.
    const key = entity => entity.hi + ":" + entity.lo;
    function attach(instance, template, entity, slotId) {
        const id = key(entity);
        const slots = known(registry, id) ?? new Seen();
        if (known(slots, slotId)) throw new TypeError("component slot already registered");
        function context() {
            if (current === null || known(slots, slotId) !== instance) throw new ReferenceError("component is outside a live callback");
            return current;
        }
        function components(entity) {
            context();
            const result = [];
            const matches = known(registry, key(entity));
            if (matches) each(matches, value => { result[result.length] = value; });
            return result;
        }
        let resolve;
        const object = template.__mengine_object(freeze(entity), freeze({ context, components }), bind => { resolve = bind; });
        defineProperty(instance, "gameObject", { value: object });
        defineProperty(instance, "slotId", { value: slotId });
        if (resolve) remember(fieldResolvers, instance, resolve);
        remember(slots, slotId, instance);
        remember(registry, id, slots);
    }

    function componentField(instance, entity, type) {
        const resolve = known(fieldResolvers, instance);
        if (!resolve) throw new ReferenceError("component field requires an attached SDK instance");
        return resolve(freeze(entity), type);
    }

    function detach(instance, entity, slotId) {
        const id = key(entity);
        const slots = known(registry, id);
        if (!slots || known(slots, slotId) !== instance) return;
        forget(fieldResolvers, instance);
        forget(slots, slotId);
        if (!slots.size) forget(registry, id);
    }

    function hasMethod(instance, name) {
        if (name === "constructor" || name === "__proto__" || name.startsWith("__mengine_")) return false;
        for (let owner = instance; owner && owner !== prototype; owner = getPrototypeOf(owner)) {
            const ctor = getOwnPropertyDescriptor(owner, "constructor")?.value;
            if (ctor && getOwnPropertyDescriptor(ctor, "__mengine_object")) break;
            const property = getOwnPropertyDescriptor(owner, name);
            if (property) return "value" in property;
        }
        return false;
    }

    function scope(handler, context) {
        return function() {
            const previous = current;
            current = context;
            try { return apply(handler, this, arguments); }
            finally { current = previous; }
        };
    }
    return freeze(Object.assign(instantiate, { inspect, attach, detach, componentField, hasMethod, scope }));
})()
