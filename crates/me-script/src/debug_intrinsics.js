// Capture built-ins before project scripts can replace them. Only called for verified non-proxies.
(() => {
    const own = Object.getOwnPropertyDescriptor;
    const apply = Reflect.apply;
    const create = Object.create;
    const define = Object.defineProperty;
    const typedLength = own(Object.getPrototypeOf(Uint8Array.prototype), "length").get;
    const mapSize = own(Map.prototype, "size").get;
    const setSize = own(Set.prototype, "size").get;
    const entries = Map.prototype.entries;
    const values = Set.prototype.values;
    const mapNext = Object.getPrototypeOf(new Map().entries()).next;
    const setNext = Object.getPrototypeOf(new Set().values()).next;
    const size = (value, getter) => { try { return apply(getter, value, []); } catch (_) { return -1; } };
    return {
        own,
        eval,
        typedLength: (value) => size(value, typedLength),
        mapSize: (value) => size(value, mapSize),
        setSize: (value) => size(value, setSize),
        page: (value, map, start, end) => {
            const iter = apply(map ? entries : values, value, []);
            const next = map ? mapNext : setNext;
            const page = [];
            const descriptor = create(null);
            for (let i = 0; i < end; ++i) {
                const entry = apply(next, iter, []);
                if (entry.done) break;
                if (i >= start) {
                    descriptor.value = entry.value;
                    define(page, i - start, descriptor);
                }
            }
            return page;
        },
    };
})()
