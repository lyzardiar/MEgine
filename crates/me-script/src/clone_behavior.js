(() => {
    const {create, defineProperty, getOwnPropertyDescriptor, getPrototypeOf, prototype} = Object;
    const ownKeys = Reflect.ownKeys;
    const isArray = Array.isArray;
    const Seen = Map;
    const TypeError = globalThis.TypeError;
    const remember = Function.call.bind(Map.prototype.set);
    const known = Function.call.bind(Map.prototype.get);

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

    return (template) => clone(template, new Seen(), true);
})()
