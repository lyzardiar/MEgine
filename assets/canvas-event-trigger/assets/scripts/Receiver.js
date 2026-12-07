export default {
    onPointerEnter(ctx) { ctx.log.info(`PointerEnter:${ctx.slotId}`); },
    onPointerExit(ctx) { ctx.log.info(`PointerExit:${ctx.slotId}`); },
    onPointerClick(ctx) { ctx.log.info(`PointerClick:${ctx.slotId}`); },
    onFocusGained(ctx) { ctx.log.info(`FocusGained:${ctx.slotId}`); },
    onFocusLost(ctx) { ctx.log.info(`FocusLost:${ctx.slotId}`); },
    onCanvasClick(ctx) { ctx.log.info(`BuiltInAction:${ctx.slotId}`); }
};
