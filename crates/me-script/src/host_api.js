(call => {
    const freeze = Object.freeze;
    const methods = (token, entity) => {
        const write = (op) => (...args) => {
            const target = args.length === 1 ? entity : args[0];
            call(token, op, target, args.length === 1 ? args[0] : args[1]);
        };
        const controlWrite = (op) => (target, value, notify) => call(token, op, target, value, notify);
        const groupWrite = (op) => entity === undefined ? controlWrite(op) : write(op);
        const read = (op) => (target = entity) => call(token, op, target);
        return {
            findEntityByName(name) {
                const entity = call(token, "findEntityByName", name);
                return entity === null ? null : freeze(entity);
            },
            getTransform: read("getTransform"),
            getText: read("getText"),
            getSpriteOrder: read("getSpriteOrder"),
            getSliderValue: read("getSliderValue"),
            getToggleOn: read("getToggleOn"),
            getDropdownValue: read("getDropdownValue"),
            getCanvasGroupAlpha: read("getCanvasGroupAlpha"),
            setCanvasGroupAlpha: groupWrite("setCanvasGroupAlpha"),
            getCanvasGroupInteractable: read("getCanvasGroupInteractable"),
            setCanvasGroupInteractable: groupWrite("setCanvasGroupInteractable"),
            getCanvasGroupBlocksRaycasts: read("getCanvasGroupBlocksRaycasts"),
            setCanvasGroupBlocksRaycasts: groupWrite("setCanvasGroupBlocksRaycasts"),
            getCanvasGroupIgnoreParentGroups: read("getCanvasGroupIgnoreParentGroups"),
            setCanvasGroupIgnoreParentGroups: groupWrite("setCanvasGroupIgnoreParentGroups"),
            isActive: read("isActive"),
            setPosition: write("setPosition"),
            setTransform: write("setTransform"),
            setText: write("setText"),
            setSpriteOrder: write("setSpriteOrder"),
            setSpriteColor: write("setSpriteColor"),
            setActive: write("setActive"),
            setSliderValue: controlWrite("setSliderValue"),
            setToggleOn: controlWrite("setToggleOn"),
            setDropdownValue: controlWrite("setDropdownValue"),
            setDropdownOptions: controlWrite("setDropdownOptions"),
            log: freeze({
                info: (message) => call(token, "info", message),
                warn: (message) => call(token, "warn", message),
                error: (message) => call(token, "error", message),
            }),
        };
    };
    return freeze({
        global: freeze(methods(0, undefined)),
        context(token, entity, slotId, time) {
            return freeze({ ...methods(token, freeze(entity)), entity, slotId, time: freeze(time) });
        },
        freeze,
    });
})
