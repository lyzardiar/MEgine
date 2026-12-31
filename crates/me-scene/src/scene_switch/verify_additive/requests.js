const accepted = result => { if (!result) throw new Error("scene probe request was rejected by the script API"); };
globalThis.probeLoadIndex = () => accepted(me.scene.loadAdditiveByIndex(1));
globalThis.probeLoadPath = (...args) => accepted(me.scene.loadAdditive(args[args.length - 2]));
globalThis.probeLoadMain = () => accepted(me.scene.loadAdditive("Outpost"));
globalThis.probeLoadOther = () => accepted(me.scene.loadAdditive("Sanctum"));
globalThis.probeUnload = () => accepted(me.scene.unloadAdditive());
globalThis.probeUnloadNamed = () => accepted(me.scene.unloadAdditive("Additive"));
globalThis.probeMissingFile = () => accepted(me.scene.loadAdditive("MissingFile"));
globalThis.probeMissingDependency = () => accepted(me.scene.loadAdditive("MissingDependency"));
globalThis.probeCorruptAsset = () => accepted(me.scene.loadAdditive("CorruptAsset"));
globalThis.probeSingleMissing = () => accepted(me.scene.load("MissingFile"));
globalThis.probeSingleNext = () => accepted(me.scene.load("Sanctum"));
globalThis.probeSingleMain = () => accepted(me.scene.loadByIndex(0));
globalThis.probeThrow = () => {
    accepted(me.scene.unloadAdditive());
    throw new Error("ADDITIVE_PROBE_CALLBACK_ROLLBACK");
};
globalThis.probeSceneApi = () => {
    const main = me.scene.current() ?? null;
    const additive = me.scene.additive?.() ?? null;
    const error = me.scene.lastError()?.code ?? null;
    // Return the runtime values through structured script logs.
    me.log.info("additive-probe:api:" + JSON.stringify({ main, additive, error }));
};
