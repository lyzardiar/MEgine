(() => {
    const {getOwnPropertyDescriptor, getPrototypeOf, hasOwn, prototype} = Object;
    const {ownKeys} = Reflect;
    const TypeError = globalThis.TypeError;
    return {
        keys(object) {
            const proto = getPrototypeOf(object);
            if (proto !== null && proto !== prototype) throw new TypeError("reloadState must be a plain object");
            return ownKeys(object);
        },
        data(object, key) {
            const descriptor = getOwnPropertyDescriptor(object, key);
            if (descriptor === undefined) return undefined;
            if (!hasOwn(descriptor, "value")) throw new TypeError("reloadState properties must be own data properties: " + key);
            return descriptor.value;
        },
    };
})()
