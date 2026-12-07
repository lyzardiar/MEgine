export default {
    onPrimeFault() { throw Error("ET-05 S2 fault before PointerClick"); },
    onPointerClick(ctx) { ctx.log.info(`PointerClick:${ctx.slotId}`); }
};
